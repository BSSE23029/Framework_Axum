insert into designations (tenant_id, name, senior_id, attributes)
select $1::bigint, $2::text, $3::bigint, $4::jsonb
where $3::bigint is null or exists (select 1 from designations where id = $3 and tenant_id = $1)
returning id, name, senior_id, attributes
