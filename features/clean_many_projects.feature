@pa_8_1
Feature: Clean many projects at once
  As a developer with years of accumulated projects
  I want one review and one confirmation for routine cleanup
  So that I reclaim space without repeating the same decision

  Background:
    Given my catalog contains projects with verified build output

  Scenario: Clean a large selection in one review
    Given I selected more projects than one inspection batch holds
    And some of them have nothing that can be cleaned
    When I clean the selection
    Then one review lists the output of every project that can be cleaned
    And the other projects are listed as not cleaned with their reasons
    And one confirmation cleans every selected project

  Scenario: Routine cleanup never asks for a typed code
    Given a project in my selection has unrecognised work in its build folder
    When I clean the selection
    Then the unrecognised folder is listed as not cleaned
    And I confirm the remaining output with a single button

  Scenario: A review left open is still usable
    Given I opened a cleanup review and left it open past its freshness window
    And nothing I selected has changed
    When I confirm cleanup
    Then the selected output is deleted

  Scenario: A change before confirming is shown, not hidden
    Given I am reviewing verified build output
    And new work appears in a selected build folder before I confirm
    When I confirm cleanup
    Then the changed folder is marked
    And the folders I unselected stay unselected
    And nothing is deleted until I confirm again

  Scenario: One failure does not stop the other projects
    Given I confirmed cleanup of several projects
    And another program holds a file in one project's build output
    When the cleanup finishes
    Then the other projects are cleaned
    And the result names the project that was not cleaned

  Scenario: Finished projects leave the selection
    Given I cleaned a selection of projects
    When the cleanup finishes
    Then only projects that were not cleaned remain selected

  Scenario: Permanent cleanups are kept in history
    Given I cleaned a project's build output
    When I open Cleanup history
    Then the cleanup is listed with the space it reclaimed
