-- Platform rights come only from a platform role, where the guard can see them.
select id from permissions where id = any($1) and name not like 'platform.%' and ($3::bool or name = any($2::text[]))
