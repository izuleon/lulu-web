use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteContent {
    pub brand: BrandContent,
    pub hero: HeroContent,
    pub sections: Vec<DynamicSection>,
    pub contact: ContactContent,
    pub footer: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrandContent {
    pub name: String,
    pub sub: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeroContent {
    pub eyebrow: String,
    pub title_line1: String,
    pub title_line2: String,
    pub tagline: String,
    pub description: String,
    pub primary_cta_text: String,
    pub primary_cta_link: String,
    pub secondary_cta_text: String,
    pub secondary_cta_link: String,
    #[serde(default)]
    pub image: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DynamicSection {
    pub id: String,
    pub section_type: String,
    pub nav_label: String,
    pub label: String,
    pub title: String,
    #[serde(default)]
    pub lead: String,
    #[serde(default)]
    pub paragraphs: Vec<String>,
    #[serde(default)]
    pub process_label: String,
    #[serde(default)]
    pub process_title: String,
    #[serde(default)]
    pub process: Vec<ProcessStep>,
    #[serde(default)]
    pub work_categories: Vec<WorkCategory>,
    #[serde(default)]
    pub works: Vec<WorkItem>,
    #[serde(default)]
    pub services: Vec<ServiceItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessStep {
    pub num: String,
    pub title: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkCategory {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkItem {
    pub id: String,
    pub category: String,
    pub tag: String,
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub cover_image: String,
    #[serde(default)]
    pub modal_image: String,
    #[serde(default)]
    pub modal_images: Vec<String>,
    #[serde(default)]
    pub details: String,
    #[serde(default)]
    pub approach: String,
    #[serde(default)]
    pub deliverables: String,
    #[serde(default)]
    pub year: String,
    #[serde(default)]
    pub client: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceItem {
    pub num: String,
    pub title: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactContent {
    pub label: String,
    pub title: String,
    pub lead: String,
    pub cta_text: String,
    pub cta_link: String,
    pub location: String,
    pub phone_display: String,
    pub phone_link: String,
    pub email: String,
    pub instagram_handle: String,
    pub instagram_link: String,
}
