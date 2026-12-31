use super::{Chat, Document, Item, Kind, Model, Response, Ui, steps::Row};
use crate::state::QuoteSource;

pub(super) struct Jump {
    session: String,
    reply: Option<String>,
    source: Option<QuoteSource>,
    text: String,
    requested: Option<u64>,
}

impl Jump {
    pub(super) fn direct(session: &str, source: QuoteSource, text: &str) -> Self {
        Self {
            session: session.into(),
            reply: None,
            source: Some(source),
            text: text.into(),
            requested: None,
        }
    }

    pub(super) fn reply(item: &Item, text: &str) -> Self {
        Self {
            session: item.session.clone(),
            reply: Some(item.id.clone()),
            source: None,
            text: text.into(),
            requested: None,
        }
    }
}

impl Chat {
    pub(super) fn locate_quote(
        &mut self,
        ui: &mut Ui,
        m: &Model,
        rows: &[Row<'_>],
        list: &Response,
    ) -> bool {
        let Some(mut jump) = self.jump.take() else {
            return false;
        };
        let key = &m.prefs.selected;
        if jump.session != *key {
            return false;
        }
        let view = &m.timelines[key];
        if view.loading && jump.requested.is_some() {
            self.jump = Some(jump);
            return false;
        }
        if let Some(reply) = &jump.reply {
            jump.source = m
                .prefs
                .quote_sources
                .get(key)
                .and_then(|items| items.get(reply))
                .cloned();
        }
        let target = if let Some(source) = &jump.source {
            rows.iter().position(|row| row.key().1 == source.item)
        } else {
            // Older messages contain only the quoted text. Never match the reply itself.
            let end = rows
                .iter()
                .position(|row| Some(row.key().1) == jump.reply.as_deref())
                .unwrap_or(0);
            rows[..end].iter().rposition(|row| {
                matches!(row, Row::Message { item, .. }
                    if matches!(item.kind, Kind::User | Kind::Assistant)
                        && Document::contains_quote(&item.text, item.kind == Kind::User, &jump.text))
            })
        };
        if let Some(row) = target {
            let source = jump.source.unwrap_or_else(|| rows[row].key().1.into());
            // The virtual list must materialize the row before we can reveal its paragraph.
            ui.set_top_row(list, row, 0.);
            self.media.selection.reveal(ui, source, jump.text);
            ui.toast(tr!("quote-located"));
            ui.request_repaint();
        } else if m.online
            && view.synced
            && let Some(before) = view.before
            && jump.requested.is_none_or(|last| before < last)
            && (jump.source.is_some() || jump.requested.is_none())
        {
            // Without a source ID, search only one additional page for a legacy quote.
            jump.requested = Some(before);
            ui.request_repaint();
            self.jump = Some(jump);
            return !view.loading;
        } else {
            ui.toast(tr!("quote-not-found"));
        }
        false
    }
}
