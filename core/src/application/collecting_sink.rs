//! Sink que só junta o texto da resposta, para chamadas auxiliares que não aparecem no chat (título, teste de conexão).
use std::sync::Mutex;

use crate::application::ports::TokenSink;

#[derive(Default)]
pub struct CollectingSink {
    text: Mutex<String>,
}

impl CollectingSink {
    pub fn text(&self) -> String {
        self.text.lock().unwrap().clone()
    }
}

impl TokenSink for CollectingSink {
    fn push(&self, delta: &str) {
        self.text.lock().unwrap().push_str(delta);
    }
}
