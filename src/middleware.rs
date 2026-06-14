use crate::auth::AuthManager;
use crate::errors::ErrorResponse;
use actix_web::{
    body::EitherBody,
    dev::{Service, ServiceRequest, ServiceResponse, Transform},
    web::Data,
    Error,
    HttpResponse,
};
use futures_util::future::LocalBoxFuture;
use std::future::{ready, Ready};
use std::rc::Rc;

pub struct AuthMiddleware;

impl<S, B> Transform<S, ServiceRequest> for AuthMiddleware
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    S::Future: 'static,
    B: 'static,
{
    type Response = ServiceResponse<EitherBody<B>>;
    type Error = Error;
    type InitError = ();
    type Transform = AuthMiddlewareService<S>;
    type Future = Ready<Result<Self::Transform, Self::InitError>>;

    fn new_transform(&self, service: S) -> Self::Future {
        ready(Ok(AuthMiddlewareService {
            service: Rc::new(service),
        }))
    }
}

pub struct AuthMiddlewareService<S> {
    service: Rc<S>,
}

impl<S, B> Service<ServiceRequest> for AuthMiddlewareService<S>
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    S::Future: 'static,
    B: 'static,
{
    type Response = ServiceResponse<EitherBody<B>>;
    type Error = Error;
    type Future = LocalBoxFuture<'static, Result<Self::Response, Self::Error>>;

    fn poll_ready(
        &self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        self.service.poll_ready(cx)
    }

    fn call(&self, req: ServiceRequest) -> Self::Future {
        let path = req.path().to_string();
        let _method = req.method().clone();

        let public_routes = vec![
            "/api/status",
            "/api/setup",
            "/api/login",
            "/api/logout",
            "/api/refresh",
            "/api/events",
        ];

        let is_public = public_routes.iter().any(|r| path.starts_with(r))
            || path.starts_with("/static/")
            || path == "/"
            || path.starts_with("/files/");

        if is_public {
            let res = self.service.call(req);
            return Box::pin(async move {
                res.await.map(ServiceResponse::map_into_left_body)
            });
        }

        let auth_header = req
            .headers()
            .get("Authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(|s| s.to_string());

        if let Some(auth_manager) = req.app_data::<Data<AuthManager>>() {
            if let Some(token) = auth_header {
                if auth_manager.validate_session(&token) {
                    let res = self.service.call(req);
                    return Box::pin(async move {
                        res.await.map(ServiceResponse::map_into_left_body)
                    });
                }
            }
        }

        let (req, _pl) = req.into_parts();
        let response = HttpResponse::Unauthorized()
            .json(ErrorResponse {
                error: "Authentication required".to_string(),
            })
            .map_into_right_body();

        Box::pin(async move {
            Ok(ServiceResponse::new(req, response))
        })
    }
}
