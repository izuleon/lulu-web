// @generated automatically by Diesel CLI.

diesel::table! {
    admin_users (id) {
        id -> Int4,
        username -> Text,
        password_hash -> Text,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    contact (id) {
        id -> Int4,
        label -> Text,
        title -> Text,
        lead -> Text,
        cta_text -> Text,
        cta_link -> Text,
        location -> Text,
        phone_display -> Text,
        phone_link -> Text,
        email -> Text,
        instagram_handle -> Text,
        instagram_link -> Text,
        layout -> Text,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    content_revisions (id) {
        id -> Int4,
        snapshot -> Jsonb,
        saved_at -> Timestamptz,
        saved_by -> Text,
        note -> Text,
    }
}

diesel::table! {
    hero (id) {
        id -> Int4,
        eyebrow -> Text,
        title_line1 -> Text,
        title_line2 -> Text,
        tagline -> Text,
        description -> Text,
        primary_cta_text -> Text,
        primary_cta_link -> Text,
        secondary_cta_text -> Text,
        secondary_cta_link -> Text,
        image -> Text,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    process_steps (id) {
        id -> Int4,
        section_id -> Int4,
        position -> Int4,
        num -> Text,
        title -> Text,
        description -> Text,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    section_paragraphs (id) {
        id -> Int4,
        section_id -> Int4,
        position -> Int4,
        body -> Text,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    sections (id) {
        id -> Int4,
        anchor_id -> Text,
        section_type -> Text,
        nav_label -> Text,
        label -> Text,
        title -> Text,
        lead -> Text,
        process_label -> Text,
        process_title -> Text,
        layout -> Text,
        position -> Int4,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    services (id) {
        id -> Int4,
        section_id -> Int4,
        position -> Int4,
        num -> Text,
        title -> Text,
        description -> Text,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    sessions (token_hash) {
        token_hash -> Text,
        user_id -> Int4,
        created_at -> Timestamptz,
        expires_at -> Timestamptz,
    }
}

diesel::table! {
    site_settings (id) {
        id -> Int4,
        brand_name -> Text,
        brand_sub -> Text,
        favicon_svg -> Text,
        favicon_url -> Text,
        footer -> Text,
        active_theme -> Text,
        default_locale -> Text,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    upload_variants (id) {
        id -> Int4,
        upload_id -> Int4,
        format -> Text,
        width -> Int4,
        height -> Int4,
        path -> Text,
        size_bytes -> Int8,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    uploads (id) {
        id -> Int4,
        url -> Text,
        original_filename -> Text,
        stored_path -> Text,
        mime -> Text,
        width -> Nullable<Int4>,
        height -> Nullable<Int4>,
        size_bytes -> Int8,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    work_categories (id) {
        id -> Int4,
        section_id -> Int4,
        position -> Int4,
        key -> Text,
        label -> Text,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    work_images (id) {
        id -> Int4,
        work_id -> Int4,
        position -> Int4,
        url -> Text,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    works (id) {
        id -> Int4,
        section_id -> Int4,
        position -> Int4,
        slug -> Text,
        category_key -> Text,
        tag -> Text,
        title -> Text,
        summary -> Text,
        details -> Text,
        approach -> Text,
        deliverables -> Text,
        year -> Text,
        client -> Text,
        cover_image -> Text,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::joinable!(process_steps -> sections (section_id));
diesel::joinable!(section_paragraphs -> sections (section_id));
diesel::joinable!(services -> sections (section_id));
diesel::joinable!(sessions -> admin_users (user_id));
diesel::joinable!(upload_variants -> uploads (upload_id));
diesel::joinable!(work_categories -> sections (section_id));
diesel::joinable!(work_images -> works (work_id));
diesel::joinable!(works -> sections (section_id));

diesel::allow_tables_to_appear_in_same_query!(
    admin_users,
    contact,
    content_revisions,
    hero,
    process_steps,
    section_paragraphs,
    sections,
    services,
    sessions,
    site_settings,
    upload_variants,
    uploads,
    work_categories,
    work_images,
    works,
);
