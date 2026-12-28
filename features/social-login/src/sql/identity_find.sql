select i.user_id, u.active from social_identities i join users u on u.id = i.user_id where i.provider = $1 and i.subject = $2
