use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardPageDto {
    pub max_results: i64,
    pub start_at: i64,
    pub total: i64,
    #[serde(default)]
    pub is_last: bool,
    #[serde(default)]
    pub values: Vec<BoardDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardDto {
    pub id: i64,
    pub name: String,
    #[serde(rename = "type")]
    pub board_type: String,
}
