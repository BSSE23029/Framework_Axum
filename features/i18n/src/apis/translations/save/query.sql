insert into translations (tenant_id, entity, key, field, language, body) values ($1, $2, $3, $4, $5, $6)
on conflict (tenant_id, entity, language, key, field) do update set body = excluded.body, updated_at = now()
returning entity, key, field, language, body as text
