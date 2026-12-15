import logging
import os

from md_curation.file import MdFile

browser = None


def _get_browser():
  from selenium import webdriver
  from selenium.webdriver.chrome import options
  global browser
  if browser is None:
    opts = options.Options()
    opts.headless = True
    browser = webdriver.Chrome(options=opts)
    browser.implicitly_wait(6)
  return browser


def generic_selenium_dumper(title, url, outfile_path, get_collapsible_content=False, dry_run=False):
  from selenium.common.exceptions import NoSuchElementException
  from selenium.webdriver.common.by import By
  if os.path.exists(outfile_path):
    logging.info("skipping: %s - it exists already", outfile_path)
    return
  logging.info(url)
  active_browser = _get_browser()
  active_browser.get(url)
  text = ""
  if not get_collapsible_content:
    try:
      text = active_browser.find_element(value="div.poem", by=By.CSS_SELECTOR).text
    except NoSuchElementException:
      content_element = active_browser.find_element(value=".mw-parser-output", by=By.CSS_SELECTOR)
      para_elements = content_element.find_elements_by_tag_name("p")
      text = "\n\n".join(map(lambda x: x.text, para_elements))
  else:
    text = active_browser.find_element(value=".mw-collapsible-content", by=By.CSS_SELECTOR).text
  os.makedirs(name=os.path.dirname(outfile_path), exist_ok=True)
  with open(outfile_path, "w") as outfile:
    outfile.writelines(text.replace("\n", "  \n"))
  md_file = MdFile(file_path=outfile_path)
  md_file.set_title(title=title, dry_run=dry_run)
