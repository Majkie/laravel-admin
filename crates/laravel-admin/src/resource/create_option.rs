use super::*;

pub(crate) fn form<R: Resource>() -> Form {
    form_in::<R>(&Place::at(String::new()))
}

pub(crate) async fn create<R: Resource>(panel: &Panel, request: Request) -> laravel::Result<Value> {
    let place = Place::top::<R>(panel);
    let (created, values) = create_with::<R>(&place, request).await?;
    crate::live::record::<R>(panel, Op::Created, &created).await;
    if panel.has_activity_log() {
        log::<R>(panel, key_of(&created), "create", Value::Object(values)).await?;
    }
    Ok(record(&created)
        .get(R::Model::META.key.name())
        .cloned()
        .unwrap_or(Value::Null))
}

pub(super) async fn store<R: Resource>(
    panel: &Panel,
    request: Request,
    field: &str,
    nest: Option<&Nest>,
) -> laravel::Result<Json<Value>> {
    allow(R::can_view_any(&request).await?)?;
    let form = resource_form::<R>(&Place::of::<R>(panel, nest));
    let parent_allows = R::can_create(&request).await?;
    let option = form.create_option(panel, field, request, parent_allows).await?;
    Ok(Json(json!({ "option": option })))
}

pub(super) async fn state<R: Resource>(
    panel: &Panel,
    request: Arc<Request>,
    field: &str,
    nest: Option<&Nest>,
) -> laravel::Result<Json<LiveResponse>> {
    allow(R::can_view_any(&request).await?)?;
    let form = resource_form::<R>(&Place::of::<R>(panel, nest));
    let parent_allows = R::can_create(&request).await?;
    form.create_option_state(field, request, parent_allows).await
}
