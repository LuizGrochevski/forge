use anyhow::Result;
use chrono::Local;
use rusqlite::{params, Connection};

// Caminho padrão, assumindo que forge/ e habitus/ são pastas irmãs
// dentro da home do Termux (~/forge e ~/habitus). Pode ser sobrescrito
// com a variável de ambiente FORGE_HABITUS_DB, ex:
//   export FORGE_HABITUS_DB=/caminho/absoluto/pro/habitus.db
const DEFAULT_HABITUS_DB_PATH: &str = "../habitus/habitus.db";
const HABITUS_DB_ENV_VAR: &str = "FORGE_HABITUS_DB";
const HABIT_NAME: &str = "treinar";

/// Resolve o caminho do banco do habitus: usa a variável de ambiente
/// FORGE_HABITUS_DB se ela estiver definida, senão cai no caminho padrão
/// relativo (pastas irmãs).
fn resolve_habitus_db_path() -> String {
    std::env::var(HABITUS_DB_ENV_VAR).unwrap_or_else(|_| DEFAULT_HABITUS_DB_PATH.to_string())
}

/// Marca o hábito "treinar" como feito hoje no banco do habitus.
/// Se o banco do habitus não existir nesse caminho, não faz nada e não
/// falha o forge por causa disso — é uma integração best-effort, não obrigatória.
pub fn mark_trained_today() -> Result<()> {
    let db_path = resolve_habitus_db_path();

    if !std::path::Path::new(&db_path).exists() {
        return Ok(());
    }

    let conn = Connection::open(&db_path)?;

    conn.execute(
        "INSERT OR IGNORE INTO habits (name) VALUES (?1)",
        params![HABIT_NAME],
    )?;

    let habit_id: i64 = conn.query_row(
        "SELECT id FROM habits WHERE name = ?1",
        params![HABIT_NAME],
        |row| row.get(0),
    )?;

    let today = Local::now().date_naive().to_string();
    conn.execute(
        "INSERT OR IGNORE INTO checkins (habit_id, date) VALUES (?1, ?2)",
        params![habit_id, today],
    )?;

    Ok(())
}
