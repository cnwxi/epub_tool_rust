pub(crate) mod cover;
mod rewrite_engine;
mod rewrite_task;
mod task_base;
mod unmanifested;
pub(crate) mod workspace;

pub(crate) use rewrite_task::RewriteTask;
pub(crate) use workspace::EpubWorkspace;
