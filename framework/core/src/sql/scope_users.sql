with recursive below as (
    select id from designations where senior_id = $6
    union
    select d.id from designations d join below b on d.senior_id = b.id
)
select distinct ur.user_id as "user_id!" from user_roles ur
where ur.user_id = $1 or (ur.active and case $4::text
    when 'own' then false
    when 'department' then ur.tenant_id = $3 and ur.department_id = $5
    when 'team' then ur.tenant_id = $3 and ur.designation_id in (select id from below)
    when 'seniority' then ur.tenant_id = $3 and $7 < (
        select min(ro.seniority) from user_roles o join roles ro on ro.id = o.role_id
        where o.user_id = ur.user_id and o.tenant_id = $3 and o.active)
    when 'tenant' then ur.tenant_id = $3
    when 'tree' then ur.tenant_id = any($2)
    else false
end)
