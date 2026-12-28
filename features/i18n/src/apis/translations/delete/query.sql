delete from translations where tenant_id = $1 and entity = $2 and key = $3 and field = $4 and language = $5
returning entity, key, field, language, body as text
