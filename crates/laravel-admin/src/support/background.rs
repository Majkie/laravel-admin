use crate::action::export::ExportJob;
use crate::action::import::ImportJob;
use crate::panel::{Entry, Panel};

pub(crate) enum Work {
    Export(ExportJob),
    Import(ImportJob),
}

pub(crate) async fn run(panel: &Panel, resource: &str, work: Work) -> laravel::Result<()> {
    match panel.entry(resource) {
        Some(Entry::Resource(resource)) => resource.clone().background(panel, work).await,
        _ => Err(laravel::Error::msg(format!("the panel has no resource `{resource}`"))),
    }
}
