use serde::{Deserialize, Serialize};

pub const OFFICIAL_BRAND_ID: &str = "openloka";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct BrandManifest {
    pub brand_id: String,
    pub product_name: String,
    pub publisher_name: String,
    pub website_url: Option<String>,
    pub repository_url: Option<String>,
    pub support_email: Option<String>,
    pub support_phone: Option<String>,
    pub copyright_notice: String,
    pub license_label: String,
    pub custom_logo_svg: Option<String>,
    pub bundle_identifier: String,
    pub data_dir_name: String,
    pub policy_registry_key: String,
    pub default_gateway_port: u16,
    pub virtual_model_namespace: String,
    pub preloaded_seed_dir: Option<String>,
    pub show_community_links: bool,
    pub enable_legacy_openloom_migration: bool,
}

impl Default for BrandManifest {
    fn default() -> Self {
        Self::openloka_default()
    }
}

impl BrandManifest {
    pub fn openloka_default() -> Self {
        Self {
            brand_id: OFFICIAL_BRAND_ID.to_string(),
            product_name: "OpenLoka".to_string(),
            publisher_name: "躍創科技股份有限公司 / Tradex CO., LTD.".to_string(),
            website_url: Some("https://www.tradex-tech.com/".to_string()),
            repository_url: Some("https://github.com/tradex-tech/openloka".to_string()),
            support_email: Some("service@tradex-tech.com".to_string()),
            support_phone: Some("+886-2-7742-0441 (02-7742-0441)".to_string()),
            copyright_notice: "Copyright © 2026-2027 Tradex CO., LTD. All rights reserved.".to_string(),
            license_label: "AGPL-3.0".to_string(),
            custom_logo_svg: None,
            bundle_identifier: "com.tradex-tech.openloka".to_string(),
            data_dir_name: "OpenLoka".to_string(),
            policy_registry_key: "OpenLoka".to_string(),
            default_gateway_port: 11435,
            virtual_model_namespace: OFFICIAL_BRAND_ID.to_string(),
            preloaded_seed_dir: None,
            show_community_links: true,
            enable_legacy_openloom_migration: true,
        }
    }

    pub fn is_official_openloka(&self) -> bool {
        self.brand_id.trim().eq_ignore_ascii_case(OFFICIAL_BRAND_ID)
    }

    /// Normalizes & sanitizes an external `BrandManifest` (e.g. loaded from OEM `brand.json`):
    /// - Prevents path traversal in `data_dir_name` and `policy_registry_key`.
    /// - Forces `enable_legacy_openloom_migration = false` whenever `brand_id != "openloka"`,
    ///   guaranteeing an OEM app never hijacks a user's personal `%LOCALAPPDATA%\OpenLoom` DB.
    pub fn normalized(mut self) -> Self {
        self.brand_id = sanitize_identifier(&self.brand_id, OFFICIAL_BRAND_ID);
        if self.product_name.trim().is_empty() {
            self.product_name = "OpenLoka".to_string();
        } else {
            self.product_name = self.product_name.trim().to_string();
        }
        self.data_dir_name = sanitize_dir_segment(&self.data_dir_name, "OpenLoka");
        self.policy_registry_key = sanitize_dir_segment(&self.policy_registry_key, &self.data_dir_name);
        self.virtual_model_namespace =
            sanitize_identifier(&self.virtual_model_namespace, &self.brand_id);
        if self.default_gateway_port == 0 {
            self.default_gateway_port = 11435;
        }
        if !self.is_official_openloka() {
            self.enable_legacy_openloom_migration = false;
            if !self.show_community_links {
                self.repository_url = None;
            }
        }
        self
    }

    /// Builds a clean HTTP `User-Agent` token without leaking OpenLoka identity on OEM builds.
    pub fn http_user_agent(&self, version: &str) -> String {
        let token: String = self
            .product_name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let safe_token = if token.is_empty() { "LocalAIRuntime" } else { &token };
        format!("{safe_token}/{}", version.trim())
    }
}

fn sanitize_identifier(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned
    }
}

fn sanitize_dir_segment(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    let cleaned: String = trimmed
        .chars()
        .filter(|c| {
            !matches!(
                c,
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0'
            ) && !c.is_control()
        })
        .collect();
    let cleaned = cleaned.trim_matches('.').trim();
    if cleaned.is_empty() || cleaned.contains("..") {
        fallback.to_string()
    } else {
        cleaned.to_string()
    }
}
