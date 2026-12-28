select id from permissions where id = any($1) or group_name = any($2) order by id
