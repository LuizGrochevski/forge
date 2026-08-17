use anyhow::Result;
use std::fs;
use std::path::Path;

const ACTIVE_PROFILE_FILE: &str = ".forge_active_profile";
const DEFAULT_PROFILE: &str = "default";

/// Lê qual é o perfil ativo no momento. Se o arquivo de estado ainda não
/// existir (primeira vez rodando essa feature), assume o perfil "default" —
/// o mesmo perfil pro qual seus dados antigos são migrados automaticamente.
pub fn active_profile_name() -> Result<String> {
    if Path::new(ACTIVE_PROFILE_FILE).exists() {
        let content = fs::read_to_string(ACTIVE_PROFILE_FILE)?;
        Ok(content.trim().to_string())
    } else {
        Ok(DEFAULT_PROFILE.to_string())
    }
}

/// Troca o perfil ativo, salvando num arquivo local. Isso é necessário porque
/// cada comando do forge roda um PROCESSO NOVO — não há como "lembrar" o
/// perfil escolhido de uma chamada pra outra sem persistir em disco.
pub fn set_active_profile_name(name: &str) -> Result<()> {
    fs::write(ACTIVE_PROFILE_FILE, name)?;
    Ok(())
}
