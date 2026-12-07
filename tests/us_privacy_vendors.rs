use std::collections::BTreeMap;

use laravel::config::Env;
use laravel::db::Json;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use laravel_rust_us_privacy_vendors::{
    UsPrivacyVendorsServiceProvider, Vendor, VendorIssue, VendorRisk, VendorRole, VendorsConfig,
    report,
};

fn app() -> Application {
    Application::configure()
        .replace_env(Env::from_iter([
            ("APP_ENV", "testing"),
            ("DB_CONNECTION", "primary"),
            ("DATABASE_URL", "sqlite::memory:"),
        ]))
        .with_providers(|providers| {
            providers.add(UsPrivacyVendorsServiceProvider(VendorsConfig {
                processor_checklist: vec![
                    ("instructions".into(), "Instructions".into()),
                    ("duration".into(), "Duration".into()),
                ],
                ..VendorsConfig::default()
            }));
        })
        .refresh_database()
        .create()
}

#[test]
fn processors_need_the_statutory_terms_third_parties_none() {
    let defaults = VendorsConfig::default();
    assert_eq!(defaults.processor_checklist.len(), 10);
    assert_eq!(defaults.processor_checklist[0].0, "instructions");
    assert!(defaults.third_party_checklist.is_empty());
    assert!(VendorRole::Processor.requires_contract());
    assert!(!VendorRole::ThirdParty.requires_contract());
}

#[tokio::test]
async fn issues_follow_the_vendor_lifecycle() {
    app()
        .scope(async || {
            let ticked = |keys: &[&str]| {
                Json(
                    keys.iter()
                        .map(|key| ((*key).to_owned(), true))
                        .collect::<BTreeMap<_, _>>(),
                )
            };
            let mut shipping = create!(Vendor {
                name: "ShipFast",
                role: VendorRole::Processor,
                risk: VendorRisk::High,
                business_purpose: "Deliver orders",
                dpa_signed_at: "2026-01-10".parse::<laravel::time::civil::Date>()?,
                dpa_checklist: ticked(&["instructions"]),
            })
            .await?;
            assert_eq!(shipping.missing_checklist_items(), vec!["duration"]);
            assert_eq!(shipping.issues(), vec![VendorIssue::AgreementIncomplete]);

            let hosting = create!(Vendor {
                name: "CloudBox",
                role: VendorRole::Processor,
            })
            .await?;
            assert_eq!(
                hosting.issues(),
                vec![VendorIssue::AgreementMissing],
                "processors need a contract"
            );

            let ads = create!(Vendor {
                name: "AdNet",
                role: VendorRole::ThirdParty,
                created_at: laravel::now().minus(4.years()),
            })
            .await?;
            assert_eq!(ads.risk, VendorRisk::Medium, "database default");
            assert_eq!(
                ads.issues(),
                vec![VendorIssue::ReviewDue],
                "third parties need no contract"
            );
            assert_eq!(report(true).await?.len(), 3);

            shipping.terminate().await?;
            assert_eq!(shipping.issues(), vec![VendorIssue::DataReturnPending]);
            shipping.confirm_data_returned().await?;
            assert!(shipping.issues().is_empty());
            assert_eq!(
                Vendor::active()
                    .await?
                    .iter()
                    .map(|v| v.name.as_str())
                    .collect::<Vec<_>>(),
                vec!["AdNet", "CloudBox"]
            );
            let rows = report(false).await?;
            assert!(
                rows[2].next_review.is_none(),
                "terminated vendors are not reviewed"
            );
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
}
