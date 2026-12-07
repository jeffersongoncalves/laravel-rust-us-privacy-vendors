//! Vendor register under the US state privacy laws for Laravel for Rust: the processors and third
//! parties you disclose personal data to, the controller-processor contract terms every state
//! requires (e.g. Va. Code §59.1-579(B)), periodic reviews and offboarding. Each [`Vendor`] tells
//! you what it still owes with [`Vendor::issues`].

use std::collections::BTreeMap;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::db::Json;
use laravel::foundation::ServiceProvider;
use laravel::model::{model, update};
use laravel::prelude::*;
use laravel::time::{Dates, Timestamp, ToSpan, civil::Date};
use serde::{Deserialize, Serialize};

/// Package config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorsConfig {
    /// Terms the controller-processor contract must contain: `(key, term)`.
    pub processor_checklist: Vec<(String, String)>,
    /// Terms you agreed with third parties (no statutory terms: empty by default).
    pub third_party_checklist: Vec<(String, String)>,
    /// Months between reviews, per risk tier.
    pub review_months: BTreeMap<VendorRisk, i64>,
}

fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(key, text)| ((*key).to_owned(), (*text).to_owned()))
        .collect()
}

impl Default for VendorsConfig {
    fn default() -> Self {
        Self {
            // Required by every state (e.g. Va. Code §59.1-579(B)).
            processor_checklist: pairs(&[
                (
                    "instructions",
                    "Sets out the instructions for processing the data",
                ),
                (
                    "nature_and_purpose",
                    "Describes the nature and purpose of the processing",
                ),
                ("data_types", "Lists the types of personal data processed"),
                ("duration", "States the duration of the processing"),
                (
                    "rights_and_obligations",
                    "States the rights and obligations of both parties",
                ),
                (
                    "confidentiality",
                    "Binds every person processing the data to a duty of confidentiality",
                ),
                (
                    "delete_or_return",
                    "Requires deleting or returning the data at the end of the services, unless the law requires keeping it",
                ),
                (
                    "compliance_information",
                    "Makes available the information needed to demonstrate compliance",
                ),
                (
                    "assessments",
                    "Allows and cooperates with reasonable assessments or audits, or provides an independent audit report",
                ),
                (
                    "subcontractors",
                    "Binds subcontractors to the same obligations by written contract, after notice and an opportunity to object",
                ),
            ]),
            third_party_checklist: vec![],
            review_months: BTreeMap::from([
                (VendorRisk::Low, 36),
                (VendorRisk::Medium, 24),
                (VendorRisk::High, 12),
            ]),
        }
    }
}

fn settings() -> VendorsConfig {
    laravel::config::config().section::<VendorsConfig>().clone()
}

/// Who receives the personal data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum VendorRole {
    /// Processes personal data on your behalf, under a binding contract (every state).
    Processor,
    /// Anyone else you disclose personal data to: list them in the privacy notice.
    ThirdParty,
}

impl VendorRole {
    /// Whether the state laws require a written contract with this role.
    #[must_use]
    pub const fn requires_contract(self) -> bool {
        matches!(self, Self::Processor)
    }

    /// The contract terms this role requires: `(key, term)`.
    #[must_use]
    pub fn checklist(self) -> Vec<(String, String)> {
        let config = settings();
        match self {
            Self::Processor => config.processor_checklist,
            Self::ThirdParty => config.third_party_checklist,
        }
    }
}

/// Sets how often the vendor is reviewed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum VendorRisk {
    Low,
    Medium,
    High,
}

/// A gap to fix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VendorIssue {
    AgreementMissing,
    AgreementExpired,
    AgreementIncomplete,
    ReviewDue,
    DataReturnPending,
}

impl VendorIssue {
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::AgreementMissing => "No signed contract",
            Self::AgreementExpired => "The contract has expired",
            Self::AgreementIncomplete => "The contract misses required terms",
            Self::ReviewDue => "Periodic review is due",
            Self::DataReturnPending => "Relationship ended, data deletion or return not confirmed",
        }
    }
}

/// Someone you disclose personal data to: a processor or a third party.
#[model(table = "us_privacy_vendors")]
pub struct Vendor {
    pub id: i64,
    pub name: String,
    pub role: VendorRole,
    pub services: Option<String>,
    /// The purpose of the processing the contract describes.
    pub business_purpose: Option<String>,
    pub data_categories: Option<Json<Vec<String>>>,
    #[default]
    pub risk: VendorRisk,
    pub dpa_signed_at: Option<Date>,
    pub dpa_expires_at: Option<Date>,
    /// Checklist key => ticked.
    pub dpa_checklist: Option<Json<BTreeMap<String, bool>>>,
    pub contact: Option<String>,
    pub reviewed_at: Option<Timestamp>,
    pub terminated_at: Option<Timestamp>,
    pub data_returned_at: Option<Timestamp>,
    pub notes: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Vendor {
    /// Gaps to fix. An ended relationship only owes the confirmation that the data was deleted
    /// or returned.
    #[must_use]
    pub fn issues(&self) -> Vec<VendorIssue> {
        if self.terminated_at.is_some() {
            return if self.data_returned_at.is_none() {
                vec![VendorIssue::DataReturnPending]
            } else {
                vec![]
            };
        }
        let mut issues = vec![];
        match (self.dpa_signed_at, self.dpa_expires_at) {
            (None, _) if self.role.requires_contract() => {
                issues.push(VendorIssue::AgreementMissing);
            }
            (Some(_), Some(expires)) if expires < laravel::time::today() => {
                issues.push(VendorIssue::AgreementExpired);
            }
            _ => {}
        }
        if self.dpa_signed_at.is_some() && !self.missing_checklist_items().is_empty() {
            issues.push(VendorIssue::AgreementIncomplete);
        }
        if self.next_review_at().is_past() {
            issues.push(VendorIssue::ReviewDue);
        }
        issues
    }

    /// Keys of the terms this role requires that are not ticked yet.
    #[must_use]
    pub fn missing_checklist_items(&self) -> Vec<String> {
        let ticked = self.dpa_checklist.as_ref().map(|json| &json.0);
        self.role
            .checklist()
            .into_iter()
            .map(|(key, _)| key)
            .filter(|key| ticked.and_then(|map| map.get(key)) != Some(&true))
            .collect()
    }

    /// Last review (or creation) plus the risk tier's interval.
    #[must_use]
    pub fn next_review_at(&self) -> Timestamp {
        let months = settings()
            .review_months
            .get(&self.risk)
            .copied()
            .unwrap_or(12);
        self.reviewed_at
            .unwrap_or(self.created_at)
            .plus(months.months())
    }

    /// Active (not terminated) vendors, by name.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn active() -> laravel::Result<Vec<Self>> {
        Self::query()
            .filter(Self::terminated_at.is_null())
            .order_by(Self::name.asc())
            .get()
            .await
    }

    /// # Errors
    ///
    /// When the update fails.
    pub async fn mark_reviewed(&mut self) -> laravel::Result<()> {
        let this = self;
        update!(this {
            reviewed_at: laravel::now()
        })
        .await?;
        Ok(())
    }

    /// The contract ended.
    ///
    /// # Errors
    ///
    /// When the update fails.
    pub async fn terminate(&mut self) -> laravel::Result<()> {
        let this = self;
        update!(this {
            terminated_at: laravel::now()
        })
        .await?;
        Ok(())
    }

    /// # Errors
    ///
    /// When the update fails.
    pub async fn confirm_data_returned(&mut self) -> laravel::Result<()> {
        let this = self;
        update!(this {
            data_returned_at: laravel::now()
        })
        .await?;
        Ok(())
    }
}

/// One row of the `us-privacy:vendors` report.
#[derive(Debug, Clone, Serialize)]
pub struct ReportRow {
    pub id: i64,
    pub name: String,
    pub role: VendorRole,
    pub risk: VendorRisk,
    pub next_review: Option<String>,
    pub issues: Vec<VendorIssue>,
}

/// Every vendor (or only those with issues), by name.
///
/// # Errors
///
/// When the query fails.
pub async fn report(only_issues: bool) -> laravel::Result<Vec<ReportRow>> {
    let vendors = Vendor::query().order_by(Vendor::name.asc()).get().await?;
    Ok(vendors
        .into_iter()
        .map(|vendor| ReportRow {
            next_review: vendor
                .terminated_at
                .is_none()
                .then(|| vendor.next_review_at().strftime("%Y-%m-%d").to_string()),
            issues: vendor.issues(),
            id: vendor.id,
            name: vendor.name,
            role: vendor.role,
            risk: vendor.risk,
        })
        .filter(|row| !only_issues || !row.issues.is_empty())
        .collect())
}

/// Registers the migration and `us-privacy:vendors`. Pass a [`VendorsConfig`] to change the checklists
/// or review intervals.
#[derive(Default)]
pub struct UsPrivacyVendorsServiceProvider(pub VendorsConfig);

impl ServiceProvider for UsPrivacyVendorsServiceProvider {
    fn config(&self, config: &mut Config, _env: &Env) {
        config.set(self.0.clone());
    }

    fn register(&self, app: &mut Registrar) {
        app.migrations().add(migrations());
        app.commands().add::<VendorsCommand>();
    }
}

/// `us-privacy:vendors [--json] [--issues]`.
#[derive(clap::Parser)]
#[command(
    name = "us-privacy:vendors",
    about = "List the processors and third parties you disclose personal data to and what each one still owes"
)]
pub struct VendorsCommand {
    /// Output as JSON.
    #[arg(long)]
    json: bool,
    /// Only vendors with issues.
    #[arg(long)]
    issues: bool,
}

#[laravel::console::command]
impl VendorsCommand {
    async fn handle(self) -> laravel::Result<()> {
        let rows = report(self.issues).await?;
        if self.json {
            println!("{}", serde_json::to_string_pretty(&rows)?);
            return Ok(());
        }
        if rows.is_empty() {
            println!("No vendors to show.");
            return Ok(());
        }
        let mut with_issues = 0;
        for row in &rows {
            println!(
                "#{} {} ({:?}, {:?} risk) next review: {}",
                row.id,
                row.name,
                row.role,
                row.risk,
                row.next_review.as_deref().unwrap_or("-"),
            );
            for issue in &row.issues {
                println!("    - {}", issue.description());
            }
            with_issues += usize::from(!row.issues.is_empty());
        }
        if with_issues > 0 {
            println!("{with_issues} vendor(s) with issues.");
        }
        Ok(())
    }
}

laravel::db::migrations!(fn migrations = "database/migrations");
