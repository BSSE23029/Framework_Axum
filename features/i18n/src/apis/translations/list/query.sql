select entity, key, field, language, body as text from translations
where tenant_id = $1 and ($2::text is null or entity = $2) and ($3::text is null or language = $3)
order by entity, language, key, field limit 10000
