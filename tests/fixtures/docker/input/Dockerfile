# bla image
FROM node:20 AS bla-build
ENV BLA_HOME=/srv/bla
COPY . $BLA_HOME
FROM nginx
COPY --from=bla-build /srv/bla /usr/share/nginx/html
