// Testes de integração: vivem FORA de src/, em tests/, e só enxergam
// o que a biblioteca expõe como `pub` (ao contrário dos testes unitários
// com #[cfg(test)] dentro dos próprios arquivos, que veem tudo, inclusive
// funções privadas). Isso testa o forge "de fora", como um usuário real usaria.

use forge::db;
use forge::progression::{self, Scheme, Suggestion};

/// Banco em memória, isolado por teste: cada teste começa do zero,
/// sem interferir uns nos outros nem no forge.db real usado no dia a dia.
fn setup_db() -> rusqlite::Connection {
    db::init_db(":memory:").expect("falha ao criar banco em memória")
}

#[test]
fn fluxo_completo_cadastro_log_sugestao() {
    let conn = setup_db();

    db::create_exercise(&conn, "supino").unwrap();
    db::log_workout(&conn, "supino", 60.0, 10, 3).unwrap();
    db::log_workout(&conn, "supino", 65.0, 8, 3).unwrap();

    let logs = db::history(&conn, "supino").unwrap();
    assert_eq!(logs.len(), 2, "deveria ter 2 sessões registradas");

    let (best_log, best_rm) = progression::best_sessions(&logs, 1)[0];
    assert_eq!(best_log.weight, 65.0);
    assert!((best_rm - 82.3).abs() < 0.1);

    match progression::suggest_next(&logs, Scheme::Linear, 10, 0, 0) {
        Suggestion::Repeat { weight } => assert_eq!(weight, 65.0),
        other => panic!("esperava Repeat, veio {:?}", variant_name(&other)),
    }
}

#[test]
fn delete_remove_exercicio_e_historico() {
    let conn = setup_db();

    db::create_exercise(&conn, "rosca").unwrap();
    db::log_workout(&conn, "rosca", 15.0, 12, 3).unwrap();

    assert_eq!(db::history(&conn, "rosca").unwrap().len(), 1);

    db::delete_exercise(&conn, "rosca").unwrap();

    let exercises = db::list_exercises(&conn).unwrap();
    assert!(!exercises.contains(&"rosca".to_string()), "exercício não deveria mais existir");
}

#[test]
fn deload_dispara_apos_estagnacao() {
    let conn = setup_db();

    db::create_exercise(&conn, "supino").unwrap();
    db::log_workout(&conn, "supino", 60.0, 6, 3).unwrap();
    db::log_workout(&conn, "supino", 60.0, 6, 3).unwrap();
    db::log_workout(&conn, "supino", 60.0, 6, 3).unwrap();

    let logs = db::history(&conn, "supino").unwrap();

    match progression::suggest_next(&logs, Scheme::Linear, 10, 0, 0) {
        Suggestion::Deload { new_weight } => assert_eq!(new_weight, 54.0),
        other => panic!("esperava Deload, veio {:?}", variant_name(&other)),
    }
}

#[test]
fn plano_agrupa_exercicios_na_ordem_certa() {
    let conn = setup_db();

    db::create_exercise(&conn, "supino").unwrap();
    db::create_exercise(&conn, "agachamento").unwrap();
    db::create_plan(&conn, "A").unwrap();

    db::add_to_plan(&conn, "A", "supino", 3, 10).unwrap();
    db::add_to_plan(&conn, "A", "agachamento", 4, 8).unwrap();

    let items = db::plan_items(&conn, "A").unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].exercise_name, "supino");
    assert_eq!(items[1].exercise_name, "agachamento");
}

fn variant_name(s: &Suggestion) -> &'static str {
    match s {
        Suggestion::Increase { .. } => "Increase",
        Suggestion::Repeat { .. } => "Repeat",
        Suggestion::Deload { .. } => "Deload",
        Suggestion::NoData => "NoData",
    }
}
