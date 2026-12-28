select id from email_templates where tenant_id = $1 and name = $2 and published_at is not null
