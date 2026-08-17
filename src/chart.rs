use crate::models::WorkoutLog;
use crate::progression::estimate_1rm;

const MAX_BAR_WIDTH: usize = 40;

/// Gera um gráfico de barras horizontais (ASCII) da evolução do 1RM estimado.
/// Cada linha representa uma sessão, na ordem cronológica em que foi registrada.
/// O tamanho da barra é proporcional ao maior 1RM do histórico (barra cheia = recorde).
pub fn render(logs: &[WorkoutLog]) -> String {
    if logs.is_empty() {
        return "Nenhum histórico pra exibir.".to_string();
    }

    let rms: Vec<f64> = logs
        .iter()
        .map(|log| estimate_1rm(log.weight, log.reps))
        .collect();

    let max_rm = rms.iter().cloned().fold(0.0, f64::max);

    let mut output = String::new();
    for (log, rm) in logs.iter().zip(rms.iter()) {
        let bar_len = if max_rm > 0.0 {
            ((rm / max_rm) * MAX_BAR_WIDTH as f64).round() as usize
        } else {
            0
        };
        let bar = "█".repeat(bar_len);
        output.push_str(&format!(
            "{} {:>6.1}kg {}\n",
            log.date, rm, bar
        ));
    }

    output
}
