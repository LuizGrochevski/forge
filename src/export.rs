use anyhow::Result;

use crate::models::WorkoutLog;
use crate::progression::estimate_1rm;

/// Exporta o histórico de um exercício pra CSV, com colunas:
/// date, weight_kg, reps, sets, estimated_1rm_kg
pub fn export_to_csv(logs: &[WorkoutLog], path: &str) -> Result<()> {
    let mut writer = csv::Writer::from_path(path)?;

    writer.write_record(["date", "weight_kg", "reps", "sets", "estimated_1rm_kg"])?;

    for log in logs {
        let rm = estimate_1rm(log.weight, log.reps);
        writer.write_record(&[
            log.date.to_string(),
            log.weight.to_string(),
            log.reps.to_string(),
            log.sets.to_string(),
            format!("{:.1}", rm),
        ])?;
    }

    writer.flush()?;
    Ok(())
}
