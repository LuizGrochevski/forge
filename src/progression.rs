use crate::models::WorkoutLog;

/// Estima a carga máxima (1RM) usando a fórmula de Epley:
/// 1RM = peso * (1 + reps / 30)
pub fn estimate_1rm(weight: f64, reps: i32) -> f64 {
    weight * (1.0 + reps as f64 / 30.0)
}

pub enum Suggestion {
    Increase { new_weight: f64 },
    Repeat { weight: f64 },
    Deload { new_weight: f64 },
    NoData,
}

/// Quantas sessões seguidas no MESMO peso, sem conseguir subir, disparam um deload.
pub const STAGNATION_THRESHOLD: i32 = 3;

/// Conta quantas sessões consecutivas (contando de trás pra frente) têm
/// o mesmo peso da última sessão. Serve pra detectar estagnação.
fn consecutive_same_weight(logs: &[WorkoutLog]) -> i32 {
    let last_weight = match logs.last() {
        Some(l) => l.weight,
        None => return 0,
    };

    let mut count = 0;
    for log in logs.iter().rev() {
        if log.weight == last_weight {
            count += 1;
        } else {
            break;
        }
    }
    count
}

/// Os três esquemas de progressão suportados.
pub enum Scheme {
    /// Sobe peso fixo quando bate a meta de reps (o que já existia)
    Linear,
    /// Sobe reps dentro de uma faixa (min..max); só sobe peso ao bater o topo da faixa
    Double,
    /// Alterna dia pesado/leve a cada 3 sessões, pra variar o estímulo
    Undulating,
}

/// Ponto de entrada único: delega pro esquema escolhido.
pub fn suggest_next(
    logs: &[WorkoutLog],
    scheme: Scheme,
    target_reps: i32,
    min_reps: i32,
    max_reps: i32,
) -> Suggestion {
    let base_suggestion = match scheme {
        Scheme::Linear => suggest_linear(logs, target_reps),
        Scheme::Double => suggest_double(logs, min_reps, max_reps),
        Scheme::Undulating => suggest_undulating(logs),
    };

    // Se a sugestão normal for "repetir" e você já tá travado no mesmo peso
    // por várias sessões seguidas, escala pra deload em vez de insistir pra sempre.
    if let Suggestion::Repeat { weight } = base_suggestion {
        if consecutive_same_weight(logs) >= STAGNATION_THRESHOLD {
            return Suggestion::Deload {
                new_weight: (weight * 0.9 * 2.0).round() / 2.0, // arredonda pro 0.5kg mais próximo
            };
        }
    }

    base_suggestion
}

/// Sugere o peso pro próximo treino baseado na ÚLTIMA sessão registrada:
/// - Se bateu `target_reps` em todas as séries, sugere aumentar 2.5kg
/// - Senão, sugere repetir o mesmo peso até dominar o alvo
fn suggest_linear(logs: &[WorkoutLog], target_reps: i32) -> Suggestion {
    let last = match logs.last() {
        Some(l) => l,
        None => return Suggestion::NoData,
    };

    if last.reps >= target_reps {
        Suggestion::Increase {
            new_weight: last.weight + 2.5,
        }
    } else {
        Suggestion::Repeat {
            weight: last.weight,
        }
    }
}

/// Dupla progressão: trabalha dentro de uma faixa de reps (ex: 8-12).
/// Só sobe peso quando bate o TOPO da faixa; enquanto isso, repete o peso
/// e a ideia é buscar mais uma rep a cada sessão (a lógica de "mais 1 rep"
/// fica a critério do usuário na hora de treinar — aqui só decidimos peso).
fn suggest_double(logs: &[WorkoutLog], min_reps: i32, max_reps: i32) -> Suggestion {
    let last = match logs.last() {
        Some(l) => l,
        None => return Suggestion::NoData,
    };

    if last.reps >= max_reps {
        Suggestion::Increase {
            new_weight: last.weight + 2.5,
        }
    } else {
        let _ = min_reps; // reservado pra mensagens futuras (ex: "faltam X reps pro topo")
        Suggestion::Repeat {
            weight: last.weight,
        }
    }
}

/// Ondulada simplificada: a cada 3 sessões, uma é "pesada" (peso sobe mais,
/// 5kg em vez de 2.5kg), as outras duas repetem o peso. Simula a variação
/// de intensidade de um programa ondulado sem precisar guardar um "tipo de dia"
/// separado no banco.
fn suggest_undulating(logs: &[WorkoutLog]) -> Suggestion {
    let last = match logs.last() {
        Some(l) => l,
        None => return Suggestion::NoData,
    };

    let next_session_number = logs.len(); // quantas sessões já existem = número da próxima

    if next_session_number % 3 == 0 {
        Suggestion::Increase {
            new_weight: last.weight + 5.0,
        }
    } else {
        Suggestion::Repeat {
            weight: last.weight,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn log(weight: f64, reps: i32) -> WorkoutLog {
        WorkoutLog {
            id: 0,
            date: NaiveDate::from_ymd_opt(2026, 7, 11).unwrap(),
            weight,
            reps,
            sets: 3,
        }
    }

 #[test]
    fn sugere_aumento_quando_bate_alvo() {
        let logs = vec![log(50.0, 10)];
        match suggest_linear(&logs, 10) {
            Suggestion::Increase { new_weight } => assert_eq!(new_weight, 52.5),
            _ => panic!("esperava Increase"),
        }
    }

    #[test]
    fn sugere_repetir_quando_nao_bate_alvo() {
        let logs = vec![log(50.0, 7)];
        match suggest_linear(&logs, 10) {
            Suggestion::Repeat { weight } => assert_eq!(weight, 50.0),
            _ => panic!("esperava Repeat"),
        }
    }
}

/// Encontra a sessão com o maior 1RM estimado no histórico inteiro.
/// Retorna o log correspondente + o valor do 1RM, ou None se não há histórico.
pub fn best_session(logs: &[WorkoutLog]) -> Option<(&WorkoutLog, f64)> {
    logs.iter()
        .map(|log| (log, estimate_1rm(log.weight, log.reps)))
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
}

/// Retorna as `n` melhores sessões (maior 1RM primeiro).
/// Se houver menos de `n` sessões no histórico, retorna todas as disponíveis.
pub fn best_sessions(logs: &[WorkoutLog], n: usize) -> Vec<(&WorkoutLog, f64)> {
    let mut ranked: Vec<(&WorkoutLog, f64)> = logs
        .iter()
        .map(|log| (log, estimate_1rm(log.weight, log.reps)))
        .collect();

    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    ranked.truncate(n);
    ranked
}
