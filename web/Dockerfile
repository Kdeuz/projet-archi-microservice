# Build multi-étapes. Contexte : `web/`.
FROM node:24-alpine AS build
WORKDIR /src
COPY package.json package-lock.json ./
RUN npm ci
COPY . .
RUN npm run build

# Caddy sert `dist` et relaie `/api/*` et `/ws` (voir `Caddyfile`).
FROM caddy:2.11.9-alpine
COPY Caddyfile /etc/caddy/Caddyfile
COPY --from=build /src/dist /srv
EXPOSE 80
