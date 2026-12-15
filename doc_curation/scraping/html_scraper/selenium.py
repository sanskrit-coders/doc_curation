from urllib.parse import urljoin

import logging
import os
from functools import lru_cache
import time
from bs4 import BeautifulSoup

from md_curation.file import MdFile

from urllib3.connectionpool import log as urllibLogger

urllibLogger.setLevel(logging.WARNING)

logging.basicConfig(
  level=logging.DEBUG,
  format="%(levelname)s:%(asctime)s:%(module)s:%(lineno)d %(message)s")


@lru_cache
def get_browser():
  from selenium import webdriver
  from selenium.webdriver.chrome import options
  from selenium.webdriver.remote.remote_connection import LOGGER
  LOGGER.setLevel(logging.WARNING)
  opts = options.Options()
  opts.headless = False
  browser = webdriver.Chrome(options=opts)
  browser.implicitly_wait(2)
  return browser

def get_soup(browser):
  if hasattr(browser, "page_source"):
    return BeautifulSoup(browser.page_source, features="html.parser")
  else:
    elementHTML = browser.get_attribute('outerHTML')
    return BeautifulSoup(elementHTML,'html.parser')

def get_text(browser, text_css_selector):
  from selenium.webdriver.common.by import By
  text_elements = browser.find_elements(by=By.CSS_SELECTOR, value=text_css_selector)
  texts = [text_element.text for text_element in text_elements]
  return "\n\n".join(texts)

def dump_text_from_element(url, outfile_path, text_css_selector, title_css_selector=None, heading_class=None, skip_existing=True):
  from selenium.webdriver.common.by import By
  if os.path.exists(outfile_path) and skip_existing:
    logging.info("Skipping dumping: %s to %s", url, outfile_path)
    return
  logging.info("Dumping: %s to %s", url, outfile_path)
  browser = get_browser()
  browser.get(url)
  os.makedirs(name=os.path.dirname(outfile_path), exist_ok=True)
  with open(outfile_path, "w") as outfile:
    text_elements = browser.find_elements(by=By.CSS_SELECTOR, value=text_css_selector)
    for text_element in text_elements:
      text = text_element.text + "\n"
      if heading_class is not None and text_element.get_attribute("class") == heading_class:
        outfile.writelines("\n\n## %s\n" % text)
      else:
        outfile.writelines(text.replace("\n", "  \n"))

  if title_css_selector is not None:
    title = get_title(title_css_selector)
    md_file = MdFile(file_path=outfile_path)
    md_file.set_title(title=title, dry_run=False)

  logging.info("Done: %s to %s", url, outfile_path)


def get_title(title_css_selector):
  from selenium.common.exceptions import NoSuchElementException
  from selenium.webdriver.common.by import By
  if title_css_selector is None:
    return "UNKNOWN_TITLE"
  try:
    browser = get_browser()
    title_element = browser.find_element(value=title_css_selector, by=By.CSS_SELECTOR)
    title = title_element.text.strip()
  except NoSuchElementException:
    title = "UNKNOWN_TITLE"
  return title


def dump_pages(url, out_path, next_button_css, content_css, page_id_css_selector=None, wait_between_requests=2, skip_existing=True):
  from selenium.webdriver.common.by import By
  if os.path.exists(out_path) and skip_existing:
    return 
  logging.info("Dumping: %s to %s", url, out_path)
  browser = get_browser()
  browser.get(url)
  page_number = 1
  prev_page_id = "DUMMY"
  os.makedirs(name=os.path.dirname(out_path), exist_ok=True)
  with open(out_path, "w") as outfile:
    while True:
      if page_id_css_selector is not None:
        element = browser.find_element(value=page_id_css_selector, by=By.CSS_SELECTOR)
        if element.tag_name.lower() == "input":
          page_id = element.get_attribute('value')
        else:
          page_id = element.text.strip()
        if prev_page_id == page_id:
          break
      else:
        page_id = "%03d" % page_number
      logging.info("page_id: %s", page_id)
      text = get_text(browser=browser, text_css_selector=content_css)
      outfile.write(f"[[{page_id}]]\n\n{text}\n\n")
      next_button = browser.find_element(value=next_button_css, by=By.CSS_SELECTOR)
      if next_button is None or next_button.get_attribute("disabled") == "true":
        break
      else:
        click_element(browser=browser, element=next_button, post_wait=wait_between_requests)
        page_number = page_number + 1
        prev_page_id = page_id


def click_element(browser, element, post_wait=0):
  # element.click()
  # Sometimes headless browser fails with selenium.common.exceptions.ElementClickInterceptedException: Message: element click intercepted . Then, non-headless browser works fine! Or can try https://stackoverflow.com/questions/48665001/can-not-click-on-a-element-elementclickinterceptedexception-in-splinter-selen 
  browser.execute_script("arguments[0].click();", element)
  if post_wait > 0:
    time.sleep(post_wait)




def click_link_by_text(browser, element_text, ordinal=-1, timeout=5, post_wait=0):
  from selenium.common.exceptions import NoSuchElementException, TimeoutException
  from selenium.webdriver.common.by import By
  from selenium.webdriver.support.ui import WebDriverWait
  try:
    WebDriverWait(browser, timeout).until(lambda browser: browser.find_elements(By.LINK_TEXT, element_text))
    subunit_elements = browser.find_elements(By.LINK_TEXT, element_text)
    if len(subunit_elements) == 0:
      logging.warning("Could not find %s", element_text)
      return False
    logging.info("Clicking: %s" % element_text)
    click_element(browser=browser, element=subunit_elements[ordinal], post_wait=post_wait)
    return True
  except (NoSuchElementException, TimeoutException):
    logging.warning("Could not find %s", element_text)
    return False


def get_urls(browser, dest_dir, list_url, url_css, base_url=None, scroll_pause=2, scroll_btn_css=None, use_url_cache=False):
  
  url_md_file = MdFile(file_path=os.path.join(dest_dir, "urls.md"))
  if base_url is None:
    base_url = urljoin(list_url, '.')
  from curation_utils import scraping as curation_scraping
  if not use_url_cache:
    logging.info(f"NOT Using cache {url_md_file}")
    soup = curation_scraping.scroll_and_get_soup(url=list_url, browser=browser, scroll_pause=scroll_pause, scroll_btn_css=scroll_btn_css)
    urls = [urljoin(base_url, x["href"]) for x in soup.select(url_css)]
    url_md_file.dump_to_file(metadata={"title": "URLs"}, content="\n".join(urls), dry_run=False)
  else:
    logging.info(f"Using cache {url_md_file}")
    [_, urls] = url_md_file.read()
    urls = urls.split("\n")
  urls = [url for url in urls if url != ""]
  return urls
