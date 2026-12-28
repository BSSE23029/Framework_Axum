update departments set name = coalesce($3, name), attributes = coalesce($4, attributes)
where tenant_id = $1 and id = $2
returning id, name, attributes
