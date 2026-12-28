delete from template_themes where tenant_id = $1 and id = $2 returning id, name, accent_color, header_html, footer_html
