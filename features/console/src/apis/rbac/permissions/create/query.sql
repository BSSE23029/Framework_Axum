insert into permissions (name, group_name) values ($1, coalesce($2, 'general')) returning id, name, group_name
