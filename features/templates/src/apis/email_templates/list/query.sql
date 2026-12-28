select id, name, description, channel_id, theme_id, subject, published_at, updated_at from email_templates where tenant_id = $1
