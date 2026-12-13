# hello image
FROM node:20 AS hello-build
ENV HELLO_HOME=/srv/bla
COPY . $HELLO_HOME
FROM nginx
COPY --from=hello-build /srv/bla /usr/share/nginx/html
