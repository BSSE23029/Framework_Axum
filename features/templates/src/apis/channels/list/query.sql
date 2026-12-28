select id, name, active, theme_id from template_channels where tenant_id = $1 order by name
