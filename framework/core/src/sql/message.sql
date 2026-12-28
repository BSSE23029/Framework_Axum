-- The asked language, else English.
select body from messages where code = $1 and language in ($2, 'en') order by language = $2 desc, priority desc limit 1
