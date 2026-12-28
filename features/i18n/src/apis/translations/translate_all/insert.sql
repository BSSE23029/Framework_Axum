-- A text saved by hand meanwhile wins.
insert into translations (tenant_id, entity, key, language, body)
select $1, v.entity, v.key, $2, v.body from unnest($3::text[], $4::text[], $5::text[]) as v(entity, key, body)
on conflict do nothing
