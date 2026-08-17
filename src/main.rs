use std::io::{self, Write};

use anyhow::{ensure, Result};
use clap::{Parser, Subcommand, ValueEnum};

use forge::{chart, db, export, habitus_link, profile, progression, tui};
use progression::Suggestion;

fn ask(prompt: &str) -> String {
    print!("{}", prompt);
    io::stdout().flush().unwrap();
    let mut input = String::new();
    io::stdin().read_line(&mut input).unwrap();
    input.trim().to_string()
}

#[derive(Parser)]
#[command(name = "forge")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Cadastra um novo exercício
    Exercise { name: String },
    /// Registra uma sessão de treino
    Log {
        exercise: String,
        #[arg(allow_hyphen_values = true)]
        weight: f64,
        reps: i32,
        sets: i32,
    },
    /// Lista todos os exercícios cadastrados
    List,
    /// Mostra o histórico completo de um exercício
    History { exercise: String },
    /// Sugere o peso pro próximo treino, baseado na última sessão
    Suggest {
        exercise: String,
        #[arg(long, default_value_t = 10)]
        target: i32,
        #[arg(long, value_enum, default_value_t = SchemeArg::Linear)]
        scheme: SchemeArg,
        #[arg(long, default_value_t = 8)]
        min_reps: i32,
        #[arg(long, default_value_t = 12)]
        max_reps: i32,
    },
    /// Mostra a(s) sessão(ões) com o maior 1RM já registrado
    Best {
        exercise: String,
        #[arg(long, default_value_t = 1)]
        top: usize,
    },
    /// Remove um exercício e todo o seu histórico
    Delete { exercise: String },
    /// Exporta o histórico de um exercício pra CSV
    Export {
        exercise: String,
        #[arg(long)]
        output: Option<String>,
    },
    /// Mostra um gráfico ASCII da evolução do 1RM estimado ao longo do tempo
    Chart { exercise: String },
    /// Abre o modo TUI com visão geral de todos os exercícios
    Tui,
    /// Gerencia planos de treino (A/B/C)
    Plan {
        #[command(subcommand)]
        action: PlanAction,
    },
    /// Gerencia perfis de usuário (múltiplas pessoas no mesmo banco)
    Profile {
        #[command(subcommand)]
        action: ProfileAction,
    },
}

#[derive(Subcommand)]
enum PlanAction {
    Create { name: String },
    Add {
        plan: String,
        exercise: String,
        target_sets: i32,
        target_reps: i32,
    },
    Show { plan: String },
    List,
    Run { plan: String },
}

#[derive(Subcommand)]
enum ProfileAction {
    Create { name: String },
    List,
    Use { name: String },
    Current,
}

#[derive(Clone, Copy, ValueEnum)]
enum SchemeArg {
    Linear,
    Double,
    Undulating,
}

impl From<SchemeArg> for progression::Scheme {
    fn from(s: SchemeArg) -> Self {
        match s {
            SchemeArg::Linear => progression::Scheme::Linear,
            SchemeArg::Double => progression::Scheme::Double,
            SchemeArg::Undulating => progression::Scheme::Undulating,
        }
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let conn = db::init_db("forge.db")?;

    let active_name = profile::active_profile_name()?;
    db::create_profile(&conn, &active_name)?;
    let profile_id = db::profile_id_by_name(&conn, &active_name)?;

    match cli.command {
        Commands::Exercise { name } => {
            db::create_exercise(&conn, &name, profile_id)?;
            println!("Exercício '{}' cadastrado (perfil: {}).", name, active_name);
        }
        Commands::Log { exercise, weight, reps, sets } => {
            ensure!(weight > 0.0, "Peso deve ser maior que zero (recebido: {})", weight);
            ensure!(reps > 0, "Reps deve ser maior que zero (recebido: {})", reps);
            ensure!(sets > 0, "Séries deve ser maior que zero (recebido: {})", sets);

            db::log_workout(&conn, &exercise, profile_id, weight, reps, sets)?;
            let rm = progression::estimate_1rm(weight, reps);
            println!(
                "Registrado: {} - {}kg x {} reps x {} séries. 1RM estimado: {:.1}kg",
                exercise, weight, reps, sets, rm
            );

            if let Err(e) = habitus_link::mark_trained_today() {
                eprintln!("(aviso: não consegui marcar o hábito no habitus: {})", e);
            }
        }
        Commands::List => {
            for name in db::list_exercises(&conn, profile_id)? {
                println!("- {}", name);
            }
        }
        Commands::History { exercise } => {
            let logs = db::history(&conn, &exercise, profile_id)?;
            if logs.is_empty() {
                println!("Nenhum registro pra '{}' ainda.", exercise);
                return Ok(());
            }
            for log in &logs {
                let rm = progression::estimate_1rm(log.weight, log.reps);
                println!(
                    "{} — {}kg x {} reps x {} séries (1RM est.: {:.1}kg)",
                    log.date, log.weight, log.reps, log.sets, rm
                );
            }
        }
        Commands::Suggest { exercise, target, scheme, min_reps, max_reps } => {
            let logs = db::history(&conn, &exercise, profile_id)?;
            match progression::suggest_next(&logs, scheme.into(), target, min_reps, max_reps) {
                Suggestion::Increase { new_weight } => {
                    println!(
                        "Última sessão bateu a meta de reps! Sugestão: subir pra {:.1}kg.",
                        new_weight
                    );
                }
                Suggestion::Repeat { weight } => {
                    println!(
                        "Ainda não bateu a meta de reps. Sugestão: repetir {:.1}kg até dominar.",
                        weight
                    );
                }
                Suggestion::Deload { new_weight } => {
                    println!(
                        "Você está travado no mesmo peso há {} sessões seguidas. Sugestão: deload pra {:.1}kg (recupera e retoma a progressão depois).",
                        progression::STAGNATION_THRESHOLD, new_weight
                    );
                }
                Suggestion::NoData => {
                    println!("Nenhum histórico pra '{}' ainda. Registre um treino primeiro.", exercise);
                }
            }
        }
        Commands::Best { exercise, top } => {
            let logs = db::history(&conn, &exercise, profile_id)?;
            let ranked = progression::best_sessions(&logs, top);

            if ranked.is_empty() {
                println!("Nenhum histórico pra '{}' ainda.", exercise);
                return Ok(());
            }

            println!("Top {} sessões de '{}':", ranked.len(), exercise);
            for (i, (log, rm)) in ranked.iter().enumerate() {
                println!(
                    "  {}. {} — {}kg x {} reps (1RM est.: {:.1}kg)",
                    i + 1, log.date, log.weight, log.reps, rm
                );
            }
        }
        Commands::Delete { exercise } => {
            print!(
                "Tem certeza que quer apagar '{}' e todo o histórico? (s/N): ",
                exercise
            );
            io::stdout().flush()?;

            let mut confirmation = String::new();
            io::stdin().read_line(&mut confirmation)?;

            if confirmation.trim().eq_ignore_ascii_case("s") {
                db::delete_exercise(&conn, &exercise, profile_id)?;
                println!("Exercício '{}' e todo seu histórico foram removidos.", exercise);
            } else {
                println!("Cancelado. Nada foi apagado.");
            }
        }
        Commands::Export { exercise, output } => {
            let logs = db::history(&conn, &exercise, profile_id)?;
            if logs.is_empty() {
                println!("Nenhum histórico pra '{}' ainda.", exercise);
                return Ok(());
            }

            let path = output.unwrap_or_else(|| format!("{}_history.csv", exercise));
            export::export_to_csv(&logs, &path)?;
            println!("Histórico de '{}' exportado pra {}", exercise, path);
        }
        Commands::Chart { exercise } => {
            let logs = db::history(&conn, &exercise, profile_id)?;
            println!("Evolução do 1RM — '{}':\n", exercise);
            print!("{}", chart::render(&logs));
        }
        Commands::Tui => {
            tui::run(&conn, profile_id)?;
        }
        Commands::Plan { action } => match action {
            PlanAction::Create { name } => {
                db::create_plan(&conn, &name, profile_id)?;
                println!("Plano '{}' criado.", name);
            }
            PlanAction::Add { plan, exercise, target_sets, target_reps } => {
                db::add_to_plan(&conn, &plan, &exercise, profile_id, target_sets, target_reps)?;
                println!(
                    "Adicionado ao plano '{}': {} ({} séries x {} reps)",
                    plan, exercise, target_sets, target_reps
                );
            }
            PlanAction::Show { plan } => {
                let items = db::plan_items(&conn, &plan, profile_id)?;
                if items.is_empty() {
                    println!("Plano '{}' não tem exercícios ainda.", plan);
                    return Ok(());
                }
                println!("Plano '{}':", plan);
                for item in &items {
                    println!(
                        "  - {} ({} séries x {} reps)",
                        item.exercise_name, item.target_sets, item.target_reps
                    );
                }
            }
            PlanAction::List => {
                for name in db::list_plans(&conn, profile_id)? {
                    println!("- {}", name);
                }
            }
            PlanAction::Run { plan } => {
                let items = db::plan_items(&conn, &plan, profile_id)?;
                if items.is_empty() {
                    println!("Plano '{}' não tem exercícios ainda.", plan);
                    return Ok(());
                }

                println!("Iniciando plano '{}' — {} exercício(s)\n", plan, items.len());

                for item in &items {
                    println!("== {} — meta: {}x{} ==", item.exercise_name, item.target_sets, item.target_reps);

                    let logs = db::history(&conn, &item.exercise_name, profile_id)?;
                    match progression::suggest_next(
                        &logs,
                        progression::Scheme::Linear,
                        item.target_reps,
                        0,
                        0,
                    ) {
                        Suggestion::Increase { new_weight } => {
                            println!("Sugestão: subir pra {:.1}kg.", new_weight);
                        }
                        Suggestion::Repeat { weight } => {
                            println!("Sugestão: repetir {:.1}kg.", weight);
                        }
                        Suggestion::Deload { new_weight } => {
                            println!("Sugestão: deload pra {:.1}kg (estagnado).", new_weight);
                        }
                        Suggestion::NoData => {
                            println!("Sem histórico ainda — comece com um peso confortável.");
                        }
                    }

                    let resposta = ask("Registrar esse treino agora? (s/N): ");
                    if resposta.eq_ignore_ascii_case("s") {
                        let peso_raw = ask("  Peso usado (kg): ");
                        let peso_limpo: String = peso_raw
                            .chars()
                            .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
                            .collect();
                        let weight: f64 = peso_limpo.replace(',', ".").parse().unwrap_or(0.0);
                        let reps: i32 = ask("  Reps feitas: ").parse().unwrap_or(0);
                        let sets: i32 = ask("  Séries feitas: ").parse().unwrap_or(item.target_sets);

                        if weight > 0.0 && reps > 0 && sets > 0 {
                            db::log_workout(&conn, &item.exercise_name, profile_id, weight, reps, sets)?;
                            println!("  Registrado!");
                            if let Err(e) = habitus_link::mark_trained_today() {
                                eprintln!("  (aviso: não consegui marcar o hábito no habitus: {})", e);
                            }
                            println!();
                        } else {
                            println!("  Valores inválidos, pulando o registro.\n");
                        }
                    } else {
                        println!();
                    }
                }

                println!("Plano '{}' concluído!", plan);
            }
        },
        Commands::Profile { action } => match action {
            ProfileAction::Create { name } => {
                db::create_profile(&conn, &name)?;
                println!("Perfil '{}' criado.", name);
            }
            ProfileAction::List => {
                for name in db::list_profiles(&conn)? {
                    if name == active_name {
                        println!("* {} (ativo)", name);
                    } else {
                        println!("  {}", name);
                    }
                }
            }
            ProfileAction::Use { name } => {
                let existing = db::list_profiles(&conn)?;
                ensure!(
                    existing.contains(&name),
                    "Perfil '{}' não existe. Crie primeiro com 'forge profile create {}'.",
                    name, name
                );
                profile::set_active_profile_name(&name)?;
                println!("Perfil ativo agora é '{}'.", name);
            }
            ProfileAction::Current => {
                println!("Perfil ativo: {}", active_name);
            }
        },
    }

    Ok(())
}
