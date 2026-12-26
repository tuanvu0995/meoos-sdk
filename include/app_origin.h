/* app_origin.h - where an app comes from; zero is third party, so anything unknown fails closed. */
#ifndef C3OS_APP_ORIGIN_H
#define C3OS_APP_ORIGIN_H
enum app_origin { APP_ORIGIN_THIRD_PARTY = 0, APP_ORIGIN_FIRST_PARTY = 1, APP_ORIGIN_SYSTEM = 2 };
#endif
