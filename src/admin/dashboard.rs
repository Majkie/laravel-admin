use std::time::Duration;

use laravel::db::{self, col};
use laravel::http::Request;
use laravel::prelude::*;
use laravel::task;
use laravel::time::{Dates, Timestamp};
use laravel_admin::tenancy;
use laravel_admin::{
    BadgeColumn, Chart, DashboardFilter, DashboardFilters, DateColumn, DatePreset, LazyWidget, Stat, Table,
    TableWidget, TextColumn, Trend, Widget, WidgetFilter, WidgetScope, Widgets,
};

use crate::models::{Author, Post};

pub fn filters(filters: DashboardFilters) -> DashboardFilters {
    filters
        .filter(
            DashboardFilter::date_range("period")
                .label("Created")
                .presets([
                    DatePreset::Last7Days,
                    DatePreset::Last30Days,
                    DatePreset::ThisMonth,
                    DatePreset::ThisYear,
                ])
                .default_preset(DatePreset::ThisYear),
        )
        .filter(DashboardFilter::select("status", [("draft", "Draft"), ("published", "Published")]).label("Status"))
}

fn posts_in(scope: &WidgetScope) -> db::Builder<Post> {
    let posts = tenancy::query::<Post>();
    let posts = match scope.period("period") {
        Some(period) => posts.filter(period.condition("created_at")),
        None => posts,
    };
    match scope.filter("status") {
        Some(status) => posts.filter(Post::status.eq(status)),
        None => posts,
    }
}

pub async fn widgets(request: Request, scope: WidgetScope) -> laravel::Result<Vec<Widget>> {
    let range = WidgetFilter::select(
        &request,
        "posts_over_time",
        [
            ("7", "Last 7 days"),
            ("14", "Last 14 days"),
            ("30", "Last 30 days"),
            ("90", "Last 90 days"),
        ],
    )
    .default("14");
    let days: i64 = range.value().parse().unwrap_or(14);
    let (by_status, authors, (labels, per_day)) = task::try_join!(
        posts_by_status(&scope),
        tenancy::query::<Author>().count(),
        posts_per_day(days, &scope)
    )?;
    let count = |status: &str| {
        by_status
            .iter()
            .find(|(name, _)| name == status)
            .map_or(0, |(_, total)| *total)
    };
    let (drafts, published) = (count("draft"), count("published"));
    let posts: u64 = match scope.filter("status") {
        Some(status) => count(status),
        None => by_status.iter().map(|(_, total)| total).sum(),
    };
    let half = per_day.len() / 2;
    let this_week: u64 = per_day.iter().skip(half).sum();
    let last_week: u64 = per_day.iter().take(half).sum();

    Ok(vec![
        Stat::make("Posts", posts)
            .description(format!("{this_week} in the last {} days", per_day.len() - half))
            .trend(match this_week.cmp(&last_week) {
                std::cmp::Ordering::Greater => Trend::Up,
                std::cmp::Ordering::Less => Trend::Down,
                std::cmp::Ordering::Equal => Trend::Flat,
            })
            .series(per_day.clone())
            .into(),
        Stat::make("Authors", authors)
            .description("Writing for the site")
            .into(),
        Stat::make("Drafts", drafts)
            .color("yellow")
            .description("Waiting to be published")
            .into(),
        Stat::make("Published", published)
            .color("green")
            .description("Live on the site")
            .into(),
        Chart::bar("Posts per status")
            .description("Every post, by where it is in the workflow")
            .labels(["Draft", "Published"])
            .dataset("Posts", [drafts, published])
            .column_span(4)
            .column_span_md(6)
            .into(),
        Chart::area("Posts over time")
            .description(format!("Posts created per day, last {days} days"))
            .labels(labels)
            .dataset("Posts", per_day)
            .filter(range)
            .column_span(8)
            .column_span_md(12)
            .into(),
    ])
}

pub fn lazy_widgets() -> Vec<LazyWidget> {
    vec![
        LazyWidget::make("status_mix", |_, scope| async move {
            let by_status = posts_by_status(&scope).await?;
            let (labels, totals): (Vec<_>, Vec<_>) = by_status.into_iter().unzip();
            Ok(Chart::doughnut("Status mix")
                .description("Refreshes every 30 seconds")
                .labels(labels)
                .dataset("Posts", totals)
                .poll(Duration::from_secs(30))
                .into())
        })
        .column_span(4)
        .column_span_md(6),
        LazyWidget::make("daily_status", |request, scope| async move {
            let range =
                WidgetFilter::select(&request, "daily_status", [("7", "7 days"), ("14", "14 days")]).default("7");
            let days: i64 = range.value().parse().unwrap_or(7);
            let (labels, drafts, published) = posts_per_day_by_status(days, &scope).await?;
            Ok(Chart::bar("Drafts and published")
                .description("Stacked per day")
                .labels(labels)
                .with_dataset(laravel_admin::Dataset::make("Draft", drafts).color("yellow"))
                .with_dataset(laravel_admin::Dataset::make("Published", published).color("green"))
                .stacked()
                .filter(range)
                .into())
        })
        .column_span(8)
        .column_span_md(6),
        LazyWidget::make("latest_posts", |request, scope| async move {
            let mut table = Table::make()
                .column(TextColumn::make("title"))
                .column(BadgeColumn::make("status").colors([("draft", "gray"), ("published", "green")]))
                .column(DateColumn::make("created_at").label("Created").date_time())
                .default_sort("created_at", laravel::db::Direction::Desc)
                .per_page(5);
            if let Some(period) = scope.period("period") {
                table = table.scope(period.condition("created_at"));
            }
            Ok(TableWidget::load::<Post>("Latest posts", table, &request).await?.into())
        })
        .sort(10),
    ]
}

/// How many posts have each status, with one query instead of one count per status.
async fn posts_by_status(scope: &WidgetScope) -> laravel::Result<Vec<(String, u64)>> {
    let posts = db::table("posts");
    let posts = match tenancy::table_condition("posts") {
        Some(scope) => posts.filter(scope),
        None => posts,
    };
    let posts = match scope.period("period") {
        Some(period) => posts.filter(period.condition("created_at")),
        None => posts,
    };
    let counts: Vec<(String, i64)> = posts
        .select((col("status"), col("*").count().alias("total")))
        .group_by(["status"])
        .order_by("status")
        .get()
        .await?;
    Ok(counts
        .into_iter()
        .map(|(status, total)| (status, total as u64))
        .collect())
}

/// The widgets shown above the posts table, and above an author's nested posts, where they count
/// only that author's posts.
pub fn post_widgets() -> Widgets {
    Widgets::scoped(|_, scope| async move {
        let (drafts, featured) = task::try_join!(
            scope.query::<Post>().filter(Post::status.eq("draft")).count(),
            scope.query::<Post>().filter(Post::featured.eq(true)).count(),
        )?;
        Ok(vec![
            Stat::make("Drafts", drafts).color("yellow").into(),
            Stat::make("Featured", featured).color("blue").into(),
        ])
    })
}

/// Posts created on each of the last `days` days, oldest first, with a label for each day.
async fn posts_per_day(days: i64, scope: &WidgetScope) -> laravel::Result<(Vec<String>, Vec<u64>)> {
    let first = laravel::now().minus((days - 1).days()).start_of_day()?;
    let created: Vec<Timestamp> = posts_in(scope)
        .filter(Post::created_at.ge(first.timestamp()))
        .pluck(Post::created_at)
        .await?;
    let days: Vec<_> = (0..days).map(|offset| first.plus(offset.days())).collect();
    let counts = days
        .iter()
        .map(|day| {
            let key = day.format("%Y-%m-%d");
            created.iter().filter(|at| at.format("%Y-%m-%d") == key).count() as u64
        })
        .collect();
    Ok((days.iter().map(|day| day.format("%b %-d")).collect(), counts))
}

async fn posts_per_day_by_status(days: i64, scope: &WidgetScope) -> laravel::Result<(Vec<String>, Vec<u64>, Vec<u64>)> {
    let first = laravel::now().minus((days - 1).days()).start_of_day()?;
    let posts = db::table("posts");
    let posts = match tenancy::table_condition("posts") {
        Some(scope) => posts.filter(scope),
        None => posts,
    };
    let posts = match scope.period("period") {
        Some(period) => posts.filter(period.condition("created_at")),
        None => posts,
    };
    let created: Vec<(Timestamp, String)> = posts
        .filter(col("created_at").ge(first.timestamp()))
        .select((col("created_at"), col("status")))
        .get()
        .await?;
    let days: Vec<_> = (0..days).map(|offset| first.plus(offset.days())).collect();
    let per_day = |status: &str| -> Vec<u64> {
        days.iter()
            .map(|day| {
                let key = day.format("%Y-%m-%d");
                created
                    .iter()
                    .filter(|(at, current)| current == status && at.format("%Y-%m-%d") == key)
                    .count() as u64
            })
            .collect()
    };
    Ok((
        days.iter().map(|day| day.format("%b %-d")).collect(),
        per_day("draft"),
        per_day("published"),
    ))
}
