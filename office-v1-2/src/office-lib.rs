//! FilesUP Office API v2. Public contracts are independent of the selected backend.
mod api;
#[path = "atomic-save.rs"]
mod atomic_save;
#[path = "backend-port.rs"]
mod backend_port;
#[path = "edit-command.rs"]
mod edit_command;
#[path = "file-io.rs"]
mod file_io;
#[path = "office-error.rs"]
mod office_error;
#[path = "office-session.rs"]
mod office_session;
#[path = "office-types.rs"]
mod office_types;
#[path = "save-types.rs"]
mod save_types;

#[cfg(feature = "opendoc-backend")]
#[path = "backends/opendoc/office-backend.rs"]
mod opendoc_backend;

pub use api::OfficeEngine;
pub use edit_command::*;
pub use office_error::*;
pub use office_session::OfficeSession;
pub use office_types::*;
pub use save_types::*;

pub const API_VERSION: u16 = 2;

/// Attribution texts for the selected reusable components and their bundled fonts.
pub fn third_party_notices() -> &'static str {
    concat!(
        include_str!("../licenses/opendoc-notice.txt"),
        "\n",
        include_str!("../licenses/opendoc-apache.txt"),
        "\n",
        include_str!("../licenses/craft-mit.txt"),
        "\n",
        include_str!("../licenses/craft-apache.txt"),
        "\n",
        include_str!("../licenses/carlito-ofl.txt"),
        "\n",
        include_str!("../licenses/liberation-ofl.txt"),
        "\n",
        include_str!("../licenses/noto-emoji-ofl.txt"),
        "\n",
        include_str!("../licenses/noto-symbols-ofl.txt")
    )
}

#[cfg(test)]
#[path = "../tests/support/backend-substitution.rs"]
mod backend_substitution;
