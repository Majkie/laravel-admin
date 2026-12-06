use laravel::prelude::*;

use crate::http::handlers::{posts, welcome};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);

    route.get("/posts", posts::index);
    route.get("/posts/create", posts::create);
    route.post("/posts", posts::store);
    route.get("/posts/options/{field}", posts::options);
    route.get("/posts/filter-options/{filter}", posts::filter_options);
    route.post("/posts/actions/{name}", posts::run_action);
    route.get("/posts/actions/{name}/options/{field}", posts::action_options);

    route.fallback(async || laravel::abort(404));
}
