with msg as (
  insert into messages (code, language, body, priority) values ($1, $2, $3, $4)
  on conflict (code, language) do update set body = excluded.body, priority = excluded.priority
  returning code, language, body, priority
), audit as (
  insert into admin_audit (user_id, tenant_id, action, target) select $5::bigint, $6::bigint, 'message.upsert', code || ':' || language from msg
)
select code, language, body, priority from msg
