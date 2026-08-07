# React Vite Web Frontend Dockerfile
FROM node:20-alpine as builder

WORKDIR /app

# Copy the monorepo package configuration and lock files
COPY package*.json ./

# Copy the web app package configuration
COPY apps/web/package.json ./apps/web/

# Install dependencies using the root lockfile
RUN npm ci

# Copy the rest of the web app source
COPY apps/web ./apps/web

# Build the web app
WORKDIR /app/apps/web
RUN npm run build

FROM nginx:alpine
COPY --from=builder /app/apps/web/dist /usr/share/nginx/html
COPY apps/web/nginx.conf /etc/nginx/conf.d/default.conf

EXPOSE 80
CMD ["nginx", "-g", "daemon off;"]
