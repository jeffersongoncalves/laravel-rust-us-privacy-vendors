![Laravel Rust US Privacy Vendors](banners/laravel-rust-us-privacy-vendors.png)

# Laravel Rust US Privacy Vendors

[![Release](https://img.shields.io/github/v/release/jeffersongoncalves/laravel-rust-us-privacy-vendors?style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-us-privacy-vendors/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/jeffersongoncalves/laravel-rust-us-privacy-vendors/tests.yml?branch=main&label=tests&style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-us-privacy-vendors/actions/workflows/tests.yml)
[![License](https://img.shields.io/github/license/jeffersongoncalves/laravel-rust-us-privacy-vendors?style=flat-square)](LICENSE.md)

A register of the processors and third parties you disclose personal data to, under the US state privacy laws (Virginia, Colorado, Connecticut, Texas and the other comprehensive state laws), for [Laravel for Rust](https://laravel.com/rust).

Rust port of [jeffersongoncalves/laravel-us-privacy-vendors](https://github.com/jeffersongoncalves/laravel-us-privacy-vendors).

Every state requires a binding contract between the controller and each processor, with the terms the law lists (e.g. Va. Code §59.1-579(B)). For each vendor you record:

- its **role**: processor (needs the contract) or third party (list it in the privacy notice);
- the **purpose** of the processing the contract describes;
- a **risk tier**, which sets how often the vendor must be reviewed;
- the **contract**: when it was signed and when it expires, plus the checklist of terms its role requires;
- when the relationship **ended**, and whether the data was deleted or returned.

Each vendor then tells you what it still owes.

> This package gives you tooling. It does not make you compliant on its own. Your contracts need legal review.

> Laravel for Rust is in beta (0.x). This crate follows it and may break with it until 1.0.

## Installation

```toml
[dependencies]
laravel-rust-us-privacy-vendors = { git = "https://github.com/jeffersongoncalves/laravel-rust-us-privacy-vendors" }
```

```rust
use laravel_rust_us_privacy_vendors::UsPrivacyVendorsServiceProvider;

.with_providers(|providers| {
    providers.add(UsPrivacyVendorsServiceProvider::default());
})
```

The provider registers the `us_privacy_vendors` migration and the `us-privacy:vendors` command.

## Configuration

The checklists and the review intervals live in `VendorsConfig`:

```rust
use laravel_rust_us_privacy_vendors::{UsPrivacyVendorsServiceProvider, VendorsConfig};

providers.add(UsPrivacyVendorsServiceProvider(VendorsConfig {
    third_party_checklist: vec![("limited_purposes".into(), "Limited to the agreed purposes".into())],
    ..VendorsConfig::default()
}));
```

Defaults:

- **processors**: instructions, nature and purpose, types of data, duration, rights and obligations of both parties, confidentiality, delete or return at the end, compliance information, assessments or audits, subcontractors bound by written contract after notice and an opportunity to object;
- **third parties**: no statutory terms (empty); add what you agreed.

Reviews are due every 12 months for high risk, 24 for medium and 36 for low.

## Usage

```rust
use std::collections::BTreeMap;
use laravel::db::Json;
use laravel::model::create;
use laravel_rust_us_privacy_vendors::{Vendor, VendorRisk, VendorRole};

let mut shipping = create!(Vendor {
    name: "ShipFast",
    role: VendorRole::Processor,
    business_purpose: "Deliver orders",
    data_categories: Json(vec!["name".to_owned(), "address".to_owned()]),
    risk: VendorRisk::High,
    dpa_signed_at: "2026-01-10".parse::<laravel::time::civil::Date>()?,
    dpa_checklist: Json(BTreeMap::from([("instructions".to_owned(), true)])),
})
.await?;

shipping.issues();                  // [VendorIssue::AgreementIncomplete]
shipping.missing_checklist_items(); // ["nature_and_purpose", "data_types", ...]
shipping.next_review_at();          // reviewed_at (or created_at) + interval for its risk
shipping.mark_reviewed().await?;

shipping.terminate().await?;        // contract ended
shipping.confirm_data_returned().await?;

Vendor::active().await?;            // not terminated, by name
VendorRole::Processor.checklist();  // the terms a processor's contract needs
```

### Issues

| Issue | When |
|---|---|
| `agreement_missing` | a processor has no signed contract (third parties are not flagged) |
| `agreement_expired` | `dpa_expires_at` has passed |
| `agreement_incomplete` | the contract misses a term its role requires |
| `review_due` | the last review is older than the interval for its risk tier |
| `data_return_pending` | the vendor was terminated and the data deletion or return is not confirmed |

After `terminate()`, only `data_return_pending` applies. `VendorIssue::description()` gives the text.

## Report

```bash
cargo run -- us-privacy:vendors             # every vendor, its next review and its issues
cargo run -- us-privacy:vendors --issues    # only those with issues
cargo run -- us-privacy:vendors --json
```

`report(only_issues)` returns the same rows in code.

Differences from the PHP package: the table name is fixed (`us_privacy_vendors`), and the checklists and review intervals are set in code instead of a config file.

## Testing

```bash
cargo test
```

On Windows, run the database tests in Docker (`rust:1`); SQLite paths on `D:\` trip the test database.

## License

The MIT License (MIT). See [LICENSE](LICENSE.md).
