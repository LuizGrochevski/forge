use chrono::NaiveDate;

#[derive(Debug)]
pub struct WorkoutLog {
    pub id: i64,
    pub date: NaiveDate,
    pub weight: f64,
    pub reps: i32,
    pub sets: i32,
}

#[derive(Debug)]
pub struct PlanItem {
    pub exercise_name: String,
    pub target_sets: i32,
    pub target_reps: i32,
}
