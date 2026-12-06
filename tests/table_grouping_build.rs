use laravel_admin::Table;

#[test]
#[should_panic(expected = "cannot be grouped and cursor-paginated")]
fn grouping_a_cursor_table_fails_when_it_is_built() {
    let _ = Table::default().cursor_paginate().group_by("status");
}

#[test]
#[should_panic(expected = "cannot be grouped and cursor-paginated")]
fn cursor_paginating_a_grouped_table_fails_when_it_is_built() {
    let _ = Table::default().group_by("status").cursor_paginate();
}
