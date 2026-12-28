insert into template_themes (tenant_id, name, accent_color, header_html, footer_html) values ($1, $2, $3, $4, $5) returning id, name, accent_color, header_html, footer_html
