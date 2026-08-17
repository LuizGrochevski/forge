use anyhow::Result;
use chrono::{Local, NaiveDate};
use rusqlite::{params, Connection};

use crate::models::{PlanItem, WorkoutLog};

pub fn init_db(path: &str) -> Result<Connection> {
    let conn = Connection::open(path)?;

        // Desliga a checagem de chaves estrangeiras: nosso código já cuida
    // manualmente da ordem de deleção (ex: delete_exercise apaga logs antes
    // de apagar o exercício), e migrações de schema (rename/create/drop)
    // podem deixar referências "penduradas" que o SQLite reescreve sozinho
    // ao renomear tabelas — desligar isso evita falso-positivo de FK quebrada.
    conn.execute_batch("PRAGMA foreign_keys = OFF;")?;

    // Schema original (sem profile_id) — garante compatibilidade tanto com
    // bancos novos quanto com o seu banco real já existente.
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS exercises (
            id   INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT UNIQUE NOT NULL
        );
        CREATE TABLE IF NOT EXISTS logs (
            id           INTEGER PRIMARY KEY AUTOINCREMENT,
            exercise_id  INTEGER NOT NULL,
            date         TEXT NOT NULL,
            weight       REAL NOT NULL,
            reps         INTEGER NOT NULL,
            sets         INTEGER NOT NULL,
            FOREIGN KEY(exercise_id) REFERENCES exercises(id)
        );
        CREATE TABLE IF NOT EXISTS plans (
            id   INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT UNIQUE NOT NULL
        );
        CREATE TABLE IF NOT EXISTS plan_items (
            id           INTEGER PRIMARY KEY AUTOINCREMENT,
            plan_id      INTEGER NOT NULL,
            exercise_id  INTEGER NOT NULL,
            target_sets  INTEGER NOT NULL,
            target_reps  INTEGER NOT NULL,
            FOREIGN KEY(plan_id) REFERENCES plans(id),
            FOREIGN KEY(exercise_id) REFERENCES exercises(id)
        );
        CREATE TABLE IF NOT EXISTS profiles (
            id   INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT UNIQUE NOT NULL
        );
        ",
    )?;

    // Garante o perfil "default" com id=1 (previsível), pra onde os dados
    // antigos (criados antes dessa feature existir) são migrados.
    conn.execute(
        "INSERT OR IGNORE INTO profiles (id, name) VALUES (1, 'default')",
        [],
    )?;

    migrate_add_profile_column(&conn, "exercises")?;
    migrate_add_profile_column(&conn, "plans")?;
    
     // Limpa tabelas órfãs deixadas por tentativas de migração anteriores
    // (agora seguro de fazer, já que FKs estão desligadas).
    conn.execute_batch("DROP TABLE IF EXISTS exercises_old; DROP TABLE IF EXISTS plans_old;")?;

    Ok(conn)
}

/// Checa se uma coluna existe numa tabela via PRAGMA table_info.
fn column_exists(conn: &Connection, table: &str, column: &str) -> Result<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({})", table))?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(1))?; // índice 1 = nome da coluna
    for r in rows {
        if r? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Migração: adiciona a coluna `profile_id` numa tabela que ainda não tem,
/// reconstruindo a tabela (SQLite não permite mudar constraints com ALTER
/// direto). Dados existentes recebem profile_id=1 (perfil "default"),
/// preservando 100% do histórico anterior a essa feature.
fn migrate_add_profile_column(conn: &Connection, table: &str) -> Result<()> {
    if column_exists(conn, table, "profile_id")? {
        return Ok(()); // já migrado, não faz nada
    }

    conn.execute_batch(&format!(
        "
        ALTER TABLE {table} RENAME TO {table}_old;
        CREATE TABLE {table} (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            name       TEXT NOT NULL,
            profile_id INTEGER NOT NULL DEFAULT 1,
            UNIQUE(name, profile_id)
        );
        INSERT INTO {table} (id, name, profile_id)
            SELECT id, name, 1 FROM {table}_old;
        DROP TABLE {table}_old;
        ",
        table = table
    ))?;

    Ok(())
}

pub fn create_profile(conn: &Connection, name: &str) -> Result<()> {
    conn.execute("INSERT OR IGNORE INTO profiles (name) VALUES (?1)", params![name])?;
    Ok(())
}

pub fn list_profiles(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT name FROM profiles ORDER BY name")?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    let mut names = Vec::new();
    for r in rows {
        names.push(r?);
    }
    Ok(names)
}

pub fn profile_id_by_name(conn: &Connection, name: &str) -> Result<i64> {
    let id: i64 = conn.query_row(
        "SELECT id FROM profiles WHERE name = ?1",
        params![name],
        |row| row.get(0),
    )?;
    Ok(id)
}

pub fn create_exercise(conn: &Connection, name: &str, profile_id: i64) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO exercises (name, profile_id) VALUES (?1, ?2)",
        params![name, profile_id],
    )?;
    Ok(())
}

pub fn list_exercises(conn: &Connection, profile_id: i64) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT name FROM exercises WHERE profile_id = ?1 ORDER BY name")?;
    let rows = stmt.query_map(params![profile_id], |row| row.get::<_, String>(0))?;
    let mut names = Vec::new();
    for r in rows {
        names.push(r?);
    }
    Ok(names)
}

fn exercise_id(conn: &Connection, name: &str, profile_id: i64) -> Result<i64> {
    let id: i64 = conn.query_row(
        "SELECT id FROM exercises WHERE name = ?1 AND profile_id = ?2",
        params![name, profile_id],
        |row| row.get(0),
    )?;
    Ok(id)
}

pub fn log_workout(
    conn: &Connection,
    exercise: &str,
    profile_id: i64,
    weight: f64,
    reps: i32,
    sets: i32,
) -> Result<()> {
    let ex_id = exercise_id(conn, exercise, profile_id)?;
    let today = Local::now().date_naive().to_string();
    conn.execute(
        "INSERT INTO logs (exercise_id, date, weight, reps, sets) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![ex_id, today, weight, reps, sets],
    )?;
    Ok(())
}

pub fn history(conn: &Connection, exercise: &str, profile_id: i64) -> Result<Vec<WorkoutLog>> {
    let ex_id = exercise_id(conn, exercise, profile_id)?;
    let mut stmt = conn.prepare(
        "SELECT id, date, weight, reps, sets FROM logs WHERE exercise_id = ?1 ORDER BY date ASC",
    )?;
    let rows = stmt.query_map(params![ex_id], |row| {
        let date_str: String = row.get(1)?;
        Ok(WorkoutLog {
            id: row.get(0)?,
            date: NaiveDate::parse_from_str(&date_str, "%Y-%m-%d").unwrap(),
            weight: row.get(2)?,
            reps: row.get(3)?,
            sets: row.get(4)?,
        })
    })?;

    let mut logs = Vec::new();
    for r in rows {
        logs.push(r?);
    }
    Ok(logs)
}

pub fn delete_exercise(conn: &Connection, name: &str, profile_id: i64) -> Result<()> {
    let ex_id = exercise_id(conn, name, profile_id)?;
    conn.execute("DELETE FROM logs WHERE exercise_id = ?1", params![ex_id])?;
    conn.execute("DELETE FROM exercises WHERE id = ?1", params![ex_id])?;
    Ok(())
}

pub fn create_plan(conn: &Connection, name: &str, profile_id: i64) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO plans (name, profile_id) VALUES (?1, ?2)",
        params![name, profile_id],
    )?;
    Ok(())
}

fn plan_id(conn: &Connection, name: &str, profile_id: i64) -> Result<i64> {
    let id: i64 = conn.query_row(
        "SELECT id FROM plans WHERE name = ?1 AND profile_id = ?2",
        params![name, profile_id],
        |row| row.get(0),
    )?;
    Ok(id)
}

pub fn add_to_plan(
    conn: &Connection,
    plan_name: &str,
    exercise_name: &str,
    profile_id: i64,
    target_sets: i32,
    target_reps: i32,
) -> Result<()> {
    let p_id = plan_id(conn, plan_name, profile_id)?;
    let ex_id = exercise_id(conn, exercise_name, profile_id)?;
    conn.execute(
        "INSERT INTO plan_items (plan_id, exercise_id, target_sets, target_reps) VALUES (?1, ?2, ?3, ?4)",
        params![p_id, ex_id, target_sets, target_reps],
    )?;
    Ok(())
}

pub fn plan_items(conn: &Connection, plan_name: &str, profile_id: i64) -> Result<Vec<PlanItem>> {
    let p_id = plan_id(conn, plan_name, profile_id)?;
    let mut stmt = conn.prepare(
        "SELECT e.name, pi.target_sets, pi.target_reps
         FROM plan_items pi
         JOIN exercises e ON e.id = pi.exercise_id
         WHERE pi.plan_id = ?1
         ORDER BY pi.id ASC",
    )?;
    let rows = stmt.query_map(params![p_id], |row| {
        Ok(PlanItem {
            exercise_name: row.get(0)?,
            target_sets: row.get(1)?,
            target_reps: row.get(2)?,
        })
    })?;

    let mut items = Vec::new();
    for r in rows {
        items.push(r?);
    }
    Ok(items)
}

pub fn list_plans(conn: &Connection, profile_id: i64) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT name FROM plans WHERE profile_id = ?1 ORDER BY name")?;
    let rows = stmt.query_map(params![profile_id], |row| row.get::<_, String>(0))?;
    let mut names = Vec::new();
    for r in rows {
        names.push(r?);
    }
    Ok(names)
}
