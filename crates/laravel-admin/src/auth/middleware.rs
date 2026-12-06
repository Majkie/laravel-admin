use laravel::http::{Method, Middleware, Next, Redirect, Request, Response};

pub(crate) const INTENDED: &str = "laravel_admin.intended";

pub(crate) struct RequireLogin {
    login_url: String,
    intended: String,
}

impl RequireLogin {
    pub(crate) fn new(login_url: String, intended: String) -> Self {
        Self { login_url, intended }
    }
}

impl Middleware for RequireLogin {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if request.authenticated().await? {
            return Ok(next.run(request).await);
        }
        if request.expects_json() {
            return Err(laravel::abort(401));
        }
        if *request.method() == Method::GET
            && let Ok(session) = request.session()
        {
            session.put(&self.intended, request.full_url());
        }
        Ok(Response::new(Redirect::to(self.login_url.clone())))
    }
}
