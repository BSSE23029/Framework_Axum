update template_channels set active = $3, theme_id = $4 where tenant_id = $1 and id = $2 returning id, name, active, theme_id
