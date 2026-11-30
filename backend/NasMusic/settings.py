from pathlib import Path
import os
# Build paths inside the project like this: BASE_DIR / 'subdir'.
BASE_DIR = Path(__file__).resolve().parent.parent


# Quick-start development settings - unsuitable for production
# See https://docs.djangoproject.com/en/6.0/howto/deployment/checklist/

# SECURITY WARNING: keep the secret key used in production secret!
# 生产环境通过环境变量 DJANGO_SECRET_KEY 注入；仓库里只保留占位值
SECRET_KEY = os.environ.get(
    'DJANGO_SECRET_KEY',
    'django-insecure-dev-only-placeholder-change-in-production',
)

# SECURITY WARNING: don't run with debug turned on in production!
DEBUG = True

ALLOWED_HOSTS = ['*']



# Application definition

INSTALLED_APPS = [
    'django.contrib.admin',
    'django.contrib.auth',
    'django.contrib.contenttypes',
    'django.contrib.sessions',
    'django.contrib.messages',
    'django.contrib.staticfiles',
    'rest_framework',
    'library',
    'stream',
    'scanner',
    'scraper',
    'playback',

]

# ===== API 访问令牌 =====
# 修改/删除等写操作接口（POST/PUT/PATCH/DELETE）需要携带此令牌：
#   - 请求头：Authorization: Bearer <令牌>
#   - 或查询参数：?token=<令牌>
# 可通过环境变量 NASMUSIC_API_TOKEN 覆盖；设为空字符串则停用校验
# 仓库里只放占位值，部署时务必用环境变量注入真实令牌
NASMUSIC_API_TOKEN = os.environ.get('NASMUSIC_API_TOKEN', 'change_me')

# Django REST Framework 配置 - 内网环境，禁用CSRF验证
REST_FRAMEWORK = {
    'DEFAULT_AUTHENTICATION_CLASSES': [],
    'DEFAULT_PERMISSION_CLASSES': [
        # 只读接口放行；写操作需携带有效访问令牌（见 NasMusic/token_auth.py）
        'NasMusic.token_auth.TokenRequiredForUnsafe',
    ],
    'DEFAULT_RENDERER_CLASSES': [
        'rest_framework.renderers.JSONRenderer',
    ],
    'DEFAULT_PARSER_CLASSES': [
        'rest_framework.parsers.JSONParser',
        'rest_framework.parsers.MultiPartParser',
        'rest_framework.parsers.FormParser',
    ],
}

MIDDLEWARE = [
    'django.middleware.security.SecurityMiddleware',
    'django.contrib.sessions.middleware.SessionMiddleware',
    'django.middleware.common.CommonMiddleware',
    #'django.middleware.csrf.CsrfViewMiddleware',
    'django.contrib.auth.middleware.AuthenticationMiddleware',
    'django.contrib.messages.middleware.MessageMiddleware',
    'django.middleware.clickjacking.XFrameOptionsMiddleware',
]

ROOT_URLCONF = 'NasMusic.urls'

TEMPLATES = [
    {
        'BACKEND': 'django.template.backends.django.DjangoTemplates',
        'DIRS': [],
        'APP_DIRS': True,
        'OPTIONS': {
            'context_processors': [
                'django.template.context_processors.request',
                'django.contrib.auth.context_processors.auth',
                'django.contrib.messages.context_processors.messages',
            ],
        },
    },
]

WSGI_APPLICATION = 'NasMusic.wsgi.application'



DATABASES = {
    'default': {
        'ENGINE': 'django.db.backends.sqlite3',
        'NAME': BASE_DIR / 'db.sqlite3',
        'OPTIONS': {
            'timeout': 20,  # 当数据库被锁定时，让它最多排队等待 20 秒，而不是直接报错
        }
    }
}



AUTH_PASSWORD_VALIDATORS = [
    {
        'NAME': 'django.contrib.auth.password_validation.UserAttributeSimilarityValidator',
    },
    {
        'NAME': 'django.contrib.auth.password_validation.MinimumLengthValidator',
    },
    {
        'NAME': 'django.contrib.auth.password_validation.CommonPasswordValidator',
    },
    {
        'NAME': 'django.contrib.auth.password_validation.NumericPasswordValidator',
    },
]

LANGUAGE_CODE = 'zh-hans'
TIME_ZONE = 'Asia/Shanghai'

USE_I18N = True

USE_TZ = False

# 访问静态文件的 URL 前缀
STATIC_URL = '/static/'
# 收集静态文件的物理绝对路径（宝塔 Nginx 会来这里找）
STATIC_ROOT = os.path.join(BASE_DIR, 'static_root')



# 访问上传文件的 URL 前缀
MEDIA_URL = '/media/'
# 上传文件的实际物理存放路径 (存在项目根目录的 media 文件夹下)
MEDIA_ROOT = os.path.join(BASE_DIR, 'media')