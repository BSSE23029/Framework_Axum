select name from email_templates where tenant_id = $1 and id = $2 for update
