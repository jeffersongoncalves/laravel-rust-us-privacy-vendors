use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("us_privacy_vendors", |table| {
            table.id();
            table.string("name");
            table.string("role");
            table.text("services").nullable();
            table.text("business_purpose").nullable();
            table.json("data_categories").nullable();
            table.string("risk").default("medium");
            table.date("dpa_signed_at").nullable();
            table.date("dpa_expires_at").nullable();
            table.json("dpa_checklist").nullable();
            table.string("contact").nullable();
            table.timestamp("reviewed_at").nullable();
            table.timestamp("terminated_at").nullable();
            table.timestamp("data_returned_at").nullable();
            table.text("notes").nullable();
            table.timestamps();
        })
        .await?;
    Ok(())
}
