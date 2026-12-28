update roles set name = coalesce($2, name), seniority = coalesce($3, seniority), attributes = coalesce($4, attributes)
where id = $1
returning id, name, seniority, attributes
