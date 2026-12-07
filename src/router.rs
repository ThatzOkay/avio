use std::{sync::Arc, time::Duration};

use gpui::{
    Animation, AnimationExt, AnyElement, AnyView, App, AppContext, Context, ElementId, Entity,
    Global, IntoElement, ParentElement, Render, Styled, Window, div, ease_in_out, px,
};

use crate::store::perf_store::capture;

type PageFactory = Box<dyn FnOnce(&mut App) -> AnyView>;

pub struct Router {
    pub routes: Vec<Route>,
    pub current_route: String,
    history: Vec<String>,
}

#[derive(Clone)]
pub struct RouteItem {
    pub name: String,
    pub icon: Option<String>,
    pub visible: Arc<dyn Fn(&mut App) -> bool>,
}

pub struct Route {
    route_item: RouteItem,
    page: Option<PageFactory>,
    view: Option<AnyView>,
}

impl Router {
    pub fn get_routes(&self) -> Vec<RouteItem> {
        self.routes
            .iter()
            .map(|route| route.route_item.clone())
            .collect()
    }

    pub fn find_route(&self, name: &str) -> Option<&Route> {
        self.routes
            .iter()
            .find(|route| route.route_item.name == name)
    }

    pub fn find_route_mut(&mut self, name: &str) -> Option<&mut Route> {
        self.routes
            .iter_mut()
            .find(|route| route.route_item.name == name)
    }

    pub fn find_view_from_route(&mut self, cx: &mut App, name: &str) -> Option<AnyView> {
        let route = self.find_route_mut(name)?;
        if route.view.is_none() {
            if let Some(factory) = route.page.take() {
                route.view = Some(factory(cx));
            }
        }

        route.view.clone()
    }

    pub fn navigate(&mut self, name: &str, cx: &mut Context<Self>) -> bool {
        let _span = capture::Span::new("navigate");
        if capture::enabled() {
            capture::event(&format!("route from={} to={name}", self.current_route));
        }
        if self.find_route(name).is_none() {
            return false;
        }

        if self.current_route != name {
            self.history.push(self.current_route.clone());
            self.current_route = name.to_owned();
            cx.notify();
            capture::event("route_notify");
        }

        true
    }

    pub fn go_back(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(previous_route) = self.history.pop() {
            self.current_route = previous_route;
            cx.notify();
            return true;
        }

        false
    }
}

pub fn navigate(cx: &mut App, name: &str) -> bool {
    let router = cx.global::<AppRouter>().0.clone();

    router.update(cx, |router, cx| router.navigate(name, cx))
}

pub fn go_back(cx: &mut App) -> bool {
    let router = cx.global::<AppRouter>().0.clone();

    router.update(cx, |router, cx| router.go_back(cx))
}

pub fn get_routes(cx: &mut App) -> Vec<RouteItem> {
    let router = cx.global::<AppRouter>().0.clone();

    router.read_with(cx, |router, _| router.get_routes())
}

impl Render for Router {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _span = capture::Span::new("router_render");

        let current_index = self
            .routes
            .iter()
            .position(|r| r.route_item.name == self.current_route)
            .unwrap_or(0);

        let previous_index = self
            .history
            .last()
            .and_then(|name| self.routes.iter().position(|r| &r.route_item.name == name))
            .unwrap_or(current_index);

        let direction = match current_index.cmp(&previous_index) {
            std::cmp::Ordering::Greater => 1.0,
            std::cmp::Ordering::Less => -1.0,
            std::cmp::Ordering::Equal => 0.0,
        };

        let current_route = self.current_route.clone();
        let view = self.find_view_from_route(cx, &current_route);

        div()
            .size_full()
            .overflow_hidden()
            .children(view)
            .with_animation(
                (ElementId::from("page-enter"), self.current_route.clone()),
                Animation::new(Duration::from_millis(250)).with_easing(ease_in_out),
                move |element, progress| {
                    let offset = direction * (1.0 - progress) * 100.0;

                    element.relative().left(px(offset)).opacity(progress)
                },
            )
    }
}

pub struct AppRouter(pub Entity<Router>);

impl Global for AppRouter {}

pub struct RouteBuilder {
    router: Router,
}

impl RouteBuilder {
    pub fn new() -> Self {
        RouteBuilder {
            router: Router {
                routes: Vec::new(),
                current_route: String::new(),
                history: Vec::new(),
            },
        }
    }

    pub fn add_route<T>(
        mut self,
        name: impl Into<String>,
        page: T,
        icon: Option<&str>,
        visible: impl Fn(&mut App) -> bool + 'static,
    ) -> Self
    where
        T: Render + 'static,
    {
        self.router.routes.push(Route {
            route_item: RouteItem {
                name: name.into(),
                icon: icon.map(|s| s.to_string()),
                visible: Arc::new(visible),
            },
            page: Some(Box::new(move |cx| cx.new(|_| page).into())),
            view: None,
        });

        self
    }

    pub fn build(mut self) -> Router {
        self.router.current_route = self
            .router
            .routes
            .first()
            .map_or(String::new(), |route| route.route_item.name.clone());
        self.router
    }
}
