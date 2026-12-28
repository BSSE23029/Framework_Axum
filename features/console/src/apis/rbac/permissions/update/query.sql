update permissions set name = coalesce($2, name), group_name = coalesce($3, group_name) where id = $1
returning id, name, group_name
