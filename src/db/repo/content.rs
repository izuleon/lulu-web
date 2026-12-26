//! [`ContentRepo`] for Postgres: normalised tables ⇄ [`SiteContent`].

use std::collections::HashMap;

use diesel::prelude::*;
use diesel::upsert::excluded;
use diesel::PgConnection;

use super::{ContentRepo, DbResult, RevisionMeta};
use crate::db::models::*;
use crate::db::schema;
use crate::error::DbError;
use crate::models::*;

const SINGLETON_ID: i32 = 1;

impl ContentRepo for PgConnection {
    fn has_content(&mut self) -> DbResult<bool> {
        // `hero` is only written by save_site; `site_settings` can also be
        // created by a theme change on an otherwise empty DB.
        use schema::hero::dsl as h;
        let n: i64 = h::hero.count().get_result(self)?;
        Ok(n > 0)
    }

    fn load_site(&mut self) -> DbResult<Option<SiteContent>> {
        use schema::*;

        let Some(settings) = site_settings::table
            .select(SiteSettingsRow::as_select())
            .first(self)
            .optional()?
        else {
            return Ok(None);
        };
        let hero_row = hero::table
            .select(HeroRow::as_select())
            .first(self)
            .optional()?;
        // Settings alone (e.g. only a theme was chosen) is not content.
        if hero_row.is_none() {
            return Ok(None);
        }
        let contact_row = contact::table
            .select(ContactRow::as_select())
            .first(self)
            .optional()?;

        let section_rows: Vec<SectionRow> = sections::table
            .select(SectionRow::as_select())
            .order(sections::position.asc())
            .load(self)?;
        let paragraphs: Vec<ParagraphRow> = section_paragraphs::table
            .select(ParagraphRow::as_select())
            .order((section_paragraphs::section_id, section_paragraphs::position))
            .load(self)?;
        let steps: Vec<ProcessStepRow> = process_steps::table
            .select(ProcessStepRow::as_select())
            .order((process_steps::section_id, process_steps::position))
            .load(self)?;
        let service_rows: Vec<ServiceRow> = services::table
            .select(ServiceRow::as_select())
            .order((services::section_id, services::position))
            .load(self)?;
        let categories: Vec<WorkCategoryRow> = work_categories::table
            .select(WorkCategoryRow::as_select())
            .order((work_categories::section_id, work_categories::position))
            .load(self)?;
        let work_rows: Vec<WorkRow> = works::table
            .select(WorkRow::as_select())
            .order((works::section_id, works::position))
            .load(self)?;
        let image_rows: Vec<WorkImageRow> = work_images::table
            .select(WorkImageRow::as_select())
            .order((work_images::work_id, work_images::position))
            .load(self)?;

        let mut paras_by: HashMap<i32, Vec<String>> = HashMap::new();
        for p in paragraphs {
            paras_by.entry(p.section_id).or_default().push(p.body);
        }
        let mut steps_by: HashMap<i32, Vec<ProcessStep>> = HashMap::new();
        for s in steps {
            steps_by.entry(s.section_id).or_default().push(ProcessStep {
                num: s.num,
                title: s.title,
                description: s.description,
            });
        }
        let mut services_by: HashMap<i32, Vec<ServiceItem>> = HashMap::new();
        for s in service_rows {
            services_by
                .entry(s.section_id)
                .or_default()
                .push(ServiceItem {
                    num: s.num,
                    title: s.title,
                    description: s.description,
                });
        }
        let mut cats_by: HashMap<i32, Vec<WorkCategory>> = HashMap::new();
        for c in categories {
            cats_by.entry(c.section_id).or_default().push(WorkCategory {
                id: c.key,
                label: c.label,
            });
        }
        let mut images_by: HashMap<i32, Vec<String>> = HashMap::new();
        for i in image_rows {
            images_by.entry(i.work_id).or_default().push(i.url);
        }
        let mut works_by: HashMap<i32, Vec<WorkItem>> = HashMap::new();
        for w in work_rows {
            let images = images_by.remove(&w.id).unwrap_or_default();
            works_by.entry(w.section_id).or_default().push(WorkItem {
                slug: w.slug,
                category: w.category_key,
                tag: w.tag,
                title: w.title,
                summary: w.summary,
                cover_image: w.cover_image,
                images,
                details: w.details,
                approach: w.approach,
                deliverables: w.deliverables,
                year: w.year,
                client: w.client,
                modal_image: String::new(),
                modal_images: vec![],
            });
        }

        let sections_out = section_rows
            .into_iter()
            .map(|s| DynamicSection {
                paragraphs: paras_by.remove(&s.id).unwrap_or_default(),
                process: steps_by.remove(&s.id).unwrap_or_default(),
                services: services_by.remove(&s.id).unwrap_or_default(),
                work_categories: cats_by.remove(&s.id).unwrap_or_default(),
                works: works_by.remove(&s.id).unwrap_or_default(),
                id: s.anchor_id,
                section_type: s.section_type,
                nav_label: s.nav_label,
                label: s.label,
                title: s.title,
                lead: s.lead,
                process_label: s.process_label,
                process_title: s.process_title,
                layout: s.layout,
            })
            .collect();

        Ok(Some(SiteContent {
            brand: BrandContent {
                name: settings.brand_name,
                sub: settings.brand_sub,
                favicon_svg: settings.favicon_svg,
                favicon_url: settings.favicon_url,
            },
            hero: hero_row.map(hero_from_row).unwrap_or_default(),
            sections: sections_out,
            contact: contact_row.map(contact_from_row).unwrap_or_default(),
            footer: settings.footer,
        }))
    }

    fn save_site(&mut self, content: &SiteContent, meta: &RevisionMeta) -> DbResult<i32> {
        self.transaction::<_, DbError, _>(|conn| {
            write_singletons(conn, content)?;
            write_sections(conn, &content.sections)?;
            let rev_id = write_revision(conn, content, meta)?;
            Ok(rev_id)
        })
    }
}

fn write_singletons(conn: &mut PgConnection, c: &SiteContent) -> DbResult<()> {
    use schema::{contact, hero, site_settings};

    let settings = SiteSettingsContent {
        id: SINGLETON_ID,
        brand_name: &c.brand.name,
        brand_sub: &c.brand.sub,
        favicon_svg: &c.brand.favicon_svg,
        favicon_url: &c.brand.favicon_url,
        footer: &c.footer,
    };
    diesel::insert_into(site_settings::table)
        .values(&settings)
        .on_conflict(site_settings::id)
        .do_update()
        .set((
            site_settings::brand_name.eq(excluded(site_settings::brand_name)),
            site_settings::brand_sub.eq(excluded(site_settings::brand_sub)),
            site_settings::favicon_svg.eq(excluded(site_settings::favicon_svg)),
            site_settings::favicon_url.eq(excluded(site_settings::favicon_url)),
            site_settings::footer.eq(excluded(site_settings::footer)),
        ))
        .execute(conn)?;

    let h = hero_to_row(&c.hero);
    diesel::insert_into(hero::table)
        .values(&h)
        .on_conflict(hero::id)
        .do_update()
        .set(&h)
        .execute(conn)?;

    let ct = contact_to_row(&c.contact);
    diesel::insert_into(contact::table)
        .values(&ct)
        .on_conflict(contact::id)
        .do_update()
        .set(&ct)
        .execute(conn)?;
    Ok(())
}

/// Replace-all: delete every section (children cascade) and insert the new
/// list. Simple and correct for a whole-document editor; per-item endpoints
/// can switch to id-based syncing later.
fn write_sections(conn: &mut PgConnection, secs: &[DynamicSection]) -> DbResult<()> {
    use schema::*;

    diesel::delete(sections::table).execute(conn)?;

    for (pos, sec) in secs.iter().enumerate() {
        let section_id: i32 = diesel::insert_into(sections::table)
            .values(NewSection {
                anchor_id: &sec.id,
                section_type: &sec.section_type,
                nav_label: &sec.nav_label,
                label: &sec.label,
                title: &sec.title,
                lead: &sec.lead,
                process_label: &sec.process_label,
                process_title: &sec.process_title,
                layout: &sec.layout,
                position: to_i32(pos)?,
            })
            .returning(sections::id)
            .get_result(conn)?;

        let paras: Vec<NewParagraph<'_>> = sec
            .paragraphs
            .iter()
            .enumerate()
            .map(|(i, body)| {
                Ok(NewParagraph {
                    section_id,
                    position: to_i32(i)?,
                    body,
                })
            })
            .collect::<DbResult<_>>()?;
        if !paras.is_empty() {
            diesel::insert_into(section_paragraphs::table)
                .values(&paras)
                .execute(conn)?;
        }

        let steps: Vec<NewProcessStep<'_>> = sec
            .process
            .iter()
            .enumerate()
            .map(|(i, s)| {
                Ok(NewProcessStep {
                    section_id,
                    position: to_i32(i)?,
                    num: &s.num,
                    title: &s.title,
                    description: &s.description,
                })
            })
            .collect::<DbResult<_>>()?;
        if !steps.is_empty() {
            diesel::insert_into(process_steps::table)
                .values(&steps)
                .execute(conn)?;
        }

        let svcs: Vec<NewService<'_>> = sec
            .services
            .iter()
            .enumerate()
            .map(|(i, s)| {
                Ok(NewService {
                    section_id,
                    position: to_i32(i)?,
                    num: &s.num,
                    title: &s.title,
                    description: &s.description,
                })
            })
            .collect::<DbResult<_>>()?;
        if !svcs.is_empty() {
            diesel::insert_into(services::table)
                .values(&svcs)
                .execute(conn)?;
        }

        let cats: Vec<NewWorkCategory<'_>> = sec
            .work_categories
            .iter()
            .enumerate()
            .map(|(i, c)| {
                Ok(NewWorkCategory {
                    section_id,
                    position: to_i32(i)?,
                    key: &c.id,
                    label: &c.label,
                })
            })
            .collect::<DbResult<_>>()?;
        if !cats.is_empty() {
            diesel::insert_into(work_categories::table)
                .values(&cats)
                .execute(conn)?;
        }

        for (wpos, w) in sec.works.iter().enumerate() {
            let work_id: i32 = diesel::insert_into(works::table)
                .values(NewWork {
                    section_id,
                    position: to_i32(wpos)?,
                    slug: &w.slug,
                    category_key: &w.category,
                    tag: &w.tag,
                    title: &w.title,
                    summary: &w.summary,
                    details: &w.details,
                    approach: &w.approach,
                    deliverables: &w.deliverables,
                    year: &w.year,
                    client: &w.client,
                    cover_image: &w.cover_image,
                })
                .returning(works::id)
                .get_result(conn)?;
            let imgs: Vec<NewWorkImage<'_>> = w
                .images
                .iter()
                .enumerate()
                .map(|(i, url)| {
                    Ok(NewWorkImage {
                        work_id,
                        position: to_i32(i)?,
                        url,
                    })
                })
                .collect::<DbResult<_>>()?;
            if !imgs.is_empty() {
                diesel::insert_into(work_images::table)
                    .values(&imgs)
                    .execute(conn)?;
            }
        }
    }
    Ok(())
}

fn write_revision(conn: &mut PgConnection, c: &SiteContent, meta: &RevisionMeta) -> DbResult<i32> {
    use schema::content_revisions::dsl as r;

    let snapshot = serde_json::to_value(c).map_err(|e| DbError::Corrupt(e.to_string()))?;
    let id: i32 = diesel::insert_into(r::content_revisions)
        .values(NewRevision {
            snapshot,
            saved_by: &meta.saved_by,
            note: &meta.note,
        })
        .returning(r::id)
        .get_result(conn)?;

    // Retention: keep the newest `keep` revisions.
    let keep = meta.keep.max(1);
    let cutoff: Option<i32> = r::content_revisions
        .select(r::id)
        .order(r::id.desc())
        .offset(keep)
        .limit(1)
        .first(conn)
        .optional()?;
    if let Some(cut) = cutoff {
        diesel::delete(r::content_revisions.filter(r::id.le(cut))).execute(conn)?;
    }
    Ok(id)
}

fn to_i32(n: usize) -> DbResult<i32> {
    i32::try_from(n).map_err(|_| DbError::Corrupt(format!("position {n} out of range")))
}

fn hero_from_row(h: HeroRow) -> HeroContent {
    HeroContent {
        eyebrow: h.eyebrow,
        title_line1: h.title_line1,
        title_line2: h.title_line2,
        tagline: h.tagline,
        description: h.description,
        primary_cta_text: h.primary_cta_text,
        primary_cta_link: h.primary_cta_link,
        secondary_cta_text: h.secondary_cta_text,
        secondary_cta_link: h.secondary_cta_link,
        image: h.image,
    }
}

fn hero_to_row(h: &HeroContent) -> HeroRow {
    HeroRow {
        id: SINGLETON_ID,
        eyebrow: h.eyebrow.clone(),
        title_line1: h.title_line1.clone(),
        title_line2: h.title_line2.clone(),
        tagline: h.tagline.clone(),
        description: h.description.clone(),
        primary_cta_text: h.primary_cta_text.clone(),
        primary_cta_link: h.primary_cta_link.clone(),
        secondary_cta_text: h.secondary_cta_text.clone(),
        secondary_cta_link: h.secondary_cta_link.clone(),
        image: h.image.clone(),
    }
}

fn contact_from_row(c: ContactRow) -> ContactContent {
    ContactContent {
        label: c.label,
        title: c.title,
        lead: c.lead,
        cta_text: c.cta_text,
        cta_link: c.cta_link,
        location: c.location,
        phone_display: c.phone_display,
        phone_link: c.phone_link,
        email: c.email,
        instagram_handle: c.instagram_handle,
        instagram_link: c.instagram_link,
        layout: c.layout,
    }
}

fn contact_to_row(c: &ContactContent) -> ContactRow {
    ContactRow {
        id: SINGLETON_ID,
        label: c.label.clone(),
        title: c.title.clone(),
        lead: c.lead.clone(),
        cta_text: c.cta_text.clone(),
        cta_link: c.cta_link.clone(),
        location: c.location.clone(),
        phone_display: c.phone_display.clone(),
        phone_link: c.phone_link.clone(),
        email: c.email.clone(),
        instagram_handle: c.instagram_handle.clone(),
        instagram_link: c.instagram_link.clone(),
        layout: c.layout.clone(),
    }
}
