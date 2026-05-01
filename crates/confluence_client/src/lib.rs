pub mod client;
pub mod dto;
pub mod error;
pub mod markdown;

pub use client::ConfluenceClient;
pub use dto::{
    BodyContainer, BodyValue, ConfluencePage, ConfluencePageSummary, CqlSearchResult,
    SpaceListResult, SpaceSummary,
};
pub use error::ConfluenceError;
pub use markdown::confluence_view_to_markdown;
