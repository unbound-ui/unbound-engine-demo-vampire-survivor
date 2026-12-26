use unbound_i18n_codegen::{CatalogConfig, DEFAULT_BUILTIN_LOCALES};

fn main() {
    CatalogConfig::new("SurvivorStrings", "locales")
        .required_locales(DEFAULT_BUILTIN_LOCALES)
        .out_file("survivor_strings.rs")
        .generate();
}
