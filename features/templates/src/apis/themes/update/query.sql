update template_themes set name = $3, accent_color = $4, header_html = $5, footer_html = $6 where tenant_id = $1 and id = $2 returning id, name, accent_color, header_html, footer_html
