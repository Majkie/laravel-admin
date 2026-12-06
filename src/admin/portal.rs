use laravel_admin::{AdminUser, Panel};

use super::{CountryResource, SystemPlugin, TagResource};
use crate::models::{User, signed_in};

pub fn portal(panel: Panel) -> Panel {
    panel
        .id("app")
        .path("/app")
        .name("Portal")
        .guest()
        .user(|request| async move {
            let user = signed_in(&request).await?;
            Ok(user.map(|user| AdminUser::new(user.name).email(user.email).id(user.id)))
        })
        .database_notifications()
        .access_tokens()
        .mcp_user::<User>()
        .plugin(SystemPlugin)
        .resource::<TagResource>()
        .resource::<CountryResource>()
}
