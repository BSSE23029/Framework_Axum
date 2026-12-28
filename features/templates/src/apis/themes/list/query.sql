select id, name, accent_color, header_html, footer_html from template_themes where tenant_id = $1 order by name
